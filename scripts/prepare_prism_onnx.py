"""Export the inference network from the pinned Epsilon-Prism v760 release."""
import hashlib
import io
import json
from pathlib import Path
import struct
import sys
from zipfile import ZipFile

import numpy as np
import onnx
import torch
from torch import nn
from torch.nn import functional as F

MODEL_PATH = Path("android/app/src/main/assets/epsilon_prism_v760.onnx")
RELEASE_SHA256 = "d1c269fbbd4153ec4840fe3950cbd62fd14874bbdd263ebd377c7ae38cc48239"
SCHEMA = "eeeb4f583cd2b92a"
GROUPS = ("embedding", "encoder0", "encoder1", "final", "candidate", "discard", "gate", "reading", "outcome")
FIXED, HEADS, HEAD_WIDTH = 39, 8, 16


def weights(archive):
    if hashlib.sha256(archive.read_bytes()).hexdigest() != RELEASE_SHA256:
        raise ValueError("v760 release archive SHA-256 mismatch")
    with ZipFile(archive) as release:
        prefix = "epsilon-prism-v760/m0/"
        metadata = json.loads(release.read(prefix + "model.json"))
        if metadata != {
            "architecture": "epsilon-prism-v2", "inputSchema": SCHEMA,
            "headSchema": "391be70aa4a7bf7b",
            "shape": {"hidden": 256, "ffn": 512, "gate": 256, "depth": 2, "frontier": False},
        }:
            raise ValueError("Unexpected v760 architecture")
        data = io.BytesIO(release.read(prefix + "weights.bin"))

    def number(fmt):
        return struct.unpack(">" + fmt, data.read(struct.calcsize(fmt)))[0]

    def utf():
        return data.read(number("H")).decode("ascii")

    def require(expected):
        if data.read(len(expected)) != expected:
            raise ValueError(f"Unexpected DJL checkpoint structure at {data.tell()}")

    # DJL block version and metadata, then parameter records and their NDArray payloads.
    require(b"\x01\0\0\0\0")
    result = {}
    for group, count in zip(GROUPS, (12, 11, 11, 1, 18, 5, 8, 13, 5), strict=True):
        require(b"\x01\0\0\0\0")
        for _ in range(count):
            require(b"\0P\x01")
            name = utf()
            if (utf(), number("i"), number("B"), utf(), utf(), utf()) != (
                "NDAR", 3, 1, name, "DENSE", "FLOAT32"
            ):
                raise ValueError(f"Unexpected array header for {group}.{name}")
            shape = tuple(number("q") for _ in range(number("i")))
            data.read(2 * number("i"))  # DJL axis layout
            require(b"<")
            length = number("i")
            array = np.frombuffer(data.read(length), dtype="<f4").reshape(shape).copy()
            result[f"{group}.{name}"] = torch.from_numpy(array)
    if data.read(1) or sum(w.numel() for w in result.values()) != 1_939_604:
        raise ValueError("Unexpected v760 parameter count")
    return result


class Prism(nn.Module):
    def __init__(self, parameters, schema):
        super().__init__()
        for key, value in parameters.items():
            if key.split(".")[0] not in {"reading", "outcome"}:
                self.register_buffer(key.replace(".", "_"), value)
        self.packs = schema["packs"]
        self.relation = schema["relations"]
        self.register_buffer("tile_relations", torch.tensor(schema["tileRelations"]))
        self.main_tile = schema["mainTile"]
        self.call_discard = schema["callDiscard"]

    def weight(self, group, name):
        return getattr(self, f"{group}_{name}")

    def linear(self, x, group, name, bias=True):
        return F.linear(x, self.weight(group, name), self.weight(group, name + "Bias") if bias else None)

    def norm(self, x, group, name):
        return x * (x.square().mean(dim=-1, keepdim=True) + 1e-5).rsqrt() * self.weight(group, name)

    def pack(self, index, category, table, *scalars):
        columns, offsets, flags = (torch.tensor(v) for v in self.packs[index])
        embedded = F.embedding(category[:, columns] + offsets, table).flatten(1)
        return torch.cat((embedded, category[:, flags].float(), *scalars), dim=1)

    def relation_indices(self, attributes):
        def field(name):
            return attributes[:, self.relation[name]]

        def pair(values):
            return values[:, None], values[None, :]

        positions = torch.arange(attributes.shape[0])
        types = (positions >= 1).long() + (positions >= 5).long() + (positions >= FIXED).long()
        tq, tk = pair(types)
        tile_q, tile_k = pair(field("TILE"))
        both_tiles = (tile_q > 0) & (tile_k > 0)
        relation = self.tile_relations[(tile_q - 1).clamp(min=0) * 34 + (tile_k - 1).clamp(min=0)]
        first = torch.where(both_tiles & (relation < 15), relation + 1, 0)
        second = torch.where(both_tiles & (relation >= 15), relation - 14, 0)

        owner_q, owner_k = pair(field("OWNER"))
        seat = torch.where(owner_q > 0,
                           torch.where(owner_k > 0, (owner_k - owner_q) % 4 + 1, owner_q + 8),
                           torch.where(owner_k > 0, owner_k + 4, 0))
        event = field("EVENT")
        event_q, event_k = pair(event)
        riichi_k = field("OWNER_RIICHI_EVENT")[None, :]
        discard_q = field("OWNER_LAST_DISCARD_EVENT")[:, None]
        q_event, k_event = tq == 3, tk == 3

        def phase(number):
            return (riichi_k > 0).long() * (1 + (number >= riichi_k).long() + (number > riichi_k).long())

        riichi = torch.where(k_event, phase(event_k) + 1 + 4 * ((discard_q > 0) & (event_k > discard_q)), 0)
        riichi = riichi + torch.where(q_event & (tk == 1), phase(event_q) + 9, 0)
        delta = event_k - event_q
        magnitude = delta.abs()
        step = sum((magnitude >= t).long() for t in (1, 2, 4, 8))
        age = event[0] - event_k
        time = torch.where(q_event & k_event, delta.sign() * step + 5, 0)
        time = time + torch.where(~q_event & k_event, 10 + sum((age >= t).long() for t in (5, 9, 17)), 0)

        link_q, link_k = pair(field("LINK"))
        forward = (link_q > 0) & (link_q == event_k)
        backward = (link_k > 0) & (link_k == event_q) & ~forward
        safety = (q_event & k_event).long() * (forward.long() + 2 * backward.long())
        key_safety = 0
        query_safety = 0
        for i in range(3):
            sv_q, sv_k = pair(attributes[:, self.relation["SAFETY"] + i])
            key_safety = key_safety + torch.where(owner_q == 2 + i, sv_k, 0)
            query_safety = query_safety + torch.where(owner_k == 2 + i, sv_q, 0)
        safety = safety + torch.where((tq == 1) & (tk == 2) & (owner_q > 1), key_safety + 3, 0)
        safety = safety + torch.where((tq == 2) & (tk == 1) & (owner_k > 1), query_safety + 7, 0)
        return [segment * 16 + code for segment, code in enumerate(
            (tq * 4 + tk, first, second, seat, riichi, time, safety)
        )]

    def ffn(self, x, group):
        return x + self.linear(F.silu(self.linear(self.norm(x, group, "ffnNorm"), group, "up")), group, "down")

    def encoder(self, tokens, indices, layer):
        group = f"encoder{layer}"
        q, k, v = self.linear(self.norm(tokens, group, "attentionNorm"), group, "qkv").chunk(3, dim=-1)
        queries = q.shape[0] if layer == 0 else FIXED

        def heads(x):
            return x.reshape(-1, HEADS, HEAD_WIDTH).transpose(0, 1)

        logits = (heads(q[:queries]) @ heads(k).transpose(1, 2)) * 0.25
        table = self.weight(group, "relation")
        bias = sum(F.embedding(index[:queries], table) for index in indices).permute(2, 0, 1)
        attention = ((logits + bias).softmax(dim=-1) @ heads(v)).transpose(0, 1).reshape(-1, HEADS * HEAD_WIDTH)
        return self.ffn(tokens[:queries] + self.linear(attention, group, "output"), group)

    def transitions(self, states, category, scalars, codes, exact):
        group = "candidate"
        features = self.pack(4, category, self.weight(group, "table"), scalars, exact)
        tile = torch.where(category[:, self.call_discard] > 0, category[:, self.call_discard], category[:, self.main_tile])
        entry = states[tile.clamp(min=1) + 4] * (tile > 0).unsqueeze(1)
        start = self.linear(features, group, "project") + self.linear(entry, group, "tileEntry", False)
        q = self.linear(self.norm(start, group, "queryNorm"), group, "query").reshape(-1, HEADS, HEAD_WIDTH)
        k, v = self.linear(states, group, "keyValue").reshape(FIXED, 2, HEADS, HEAD_WIDTH).unbind(1)
        keys = F.embedding(codes, self.weight(group, "codeKey")).reshape(-1, FIXED, HEADS, HEAD_WIDTH) + k
        values = F.embedding(codes, self.weight(group, "codeValue")).reshape(-1, FIXED, HEADS, HEAD_WIDTH) + v
        logits = (q.unsqueeze(1) * keys).sum(dim=-1) * 0.25
        attended = (logits.softmax(dim=1).unsqueeze(-1) * values).sum(dim=1).flatten(1)
        return self.ffn(start + self.linear(attended, group, "output"), group)

    def scores(self, states, transitions, discard_exact, actions, action_exact):
        discard = F.silu(self.linear(self.norm(transitions, "discard", "norm"), "discard", "hidden"))
        values = (discard * self.discard_output).sum(dim=1) + (discard_exact * self.discard_exact).sum(dim=1)
        _, first, count, role, base, representative = actions.unbind(dim=1)
        first_transition = first[representative]
        position = torch.arange(values.shape[0])
        chosen_mask = (position >= first_transition[:, None]) & (position < (first_transition + count[representative])[:, None])
        chosen = torch.where(chosen_mask, values / 0.01, -1e30).softmax(dim=1) @ transitions
        ordinary = role == 0
        turn = (role == 3) | (role == 4) | (role == 6)
        representative_discard = ordinary & (representative == torch.arange(role.shape[0]))
        bar = torch.where(representative_discard, values[first_transition] / 0.01, -1e30).softmax(dim=0)
        base_transition = first_transition[base.clamp(min=0)]
        base_repr = torch.where(turn[:, None], bar @ transitions[first_transition], transitions[base_transition])
        gate_input = torch.cat((self.norm(chosen, "gate", "norm"), self.norm(base_repr, "gate", "norm"),
                                states[0].expand_as(chosen)), dim=1)
        kind = (role - 1).clamp(min=0, max=5)
        gate = self.linear(gate_input, "gate", "hidden") + self.gate_kindOffset[kind]
        gate = gate + (self.gate_exactProjection[kind] * action_exact[:, None, :]).sum(dim=2)
        delta = (F.silu(gate) * self.gate_output[kind]).sum(dim=1) + self.gate_outputBias[kind]
        delta = delta + (self.gate_exactOutput[kind] * action_exact).sum(dim=1)
        riichi = role == 1
        anchored = torch.where(ordinary, values[first_transition], torch.where(riichi, values[base_transition] + delta, delta))
        pivot = torch.where(ordinary | riichi, anchored, -1e30).max()
        return torch.where(role == 7, 0., anchored + torch.where(turn, pivot, 0.))

    def forward(self, round_category, round_scalar, seat_category, seat_scalar, tile_category,
                event_category, event_scalar, relation, transition_category, transition_scalar,
                transition_code, discard_exact, action_column, action_exact):
        tokens = torch.cat([
            self.linear(self.pack(i, category, self.weight("embedding", "table" + suffix), *scalars),
                        "embedding", "project" + suffix)
            for i, (suffix, category, scalars) in enumerate(
                (("G", round_category, (round_scalar,)), ("P", seat_category, (seat_scalar,)),
                 ("T", tile_category, ()), ("E", event_category, (event_scalar,))))
        ])
        indices = self.relation_indices(relation)
        tokens = self.encoder(self.encoder(tokens, indices, 0), indices, 1)
        states = self.norm(tokens, "final", "gain")
        transitions = self.transitions(states, transition_category, transition_scalar, transition_code, discard_exact)
        return self.scores(states, transitions, discard_exact, action_column, action_exact)


def export(archive, schema_file):
    schema = json.loads(schema_file.read_text(encoding="utf-8"))
    if schema["fingerprint"] != SCHEMA:
        raise ValueError("Unexpected upstream input schema")
    network = Prism(weights(archive), schema).eval()
    sizes = {
        "round": (1, None), "seat": (4, None), "tile": (34, None),
        "event": (3, "events"), "relation": (42, "tokens"),
        "transition": (5, "transitions"), "discard": (5, "transitions"), "action": (4, "actions"),
    }
    names = (
        "round_category", "round_scalar", "seat_category", "seat_scalar", "tile_category",
        "event_category", "event_scalar", "relation", "transition_category", "transition_scalar",
        "transition_code", "discard_exact", "action_column", "action_exact",
    )
    inputs = []
    dynamic = {"scores": {0: "actions"}}
    for name in names:
        size, axis = sizes[name.split("_")[0]]
        dtype = torch.long if name.endswith(("category", "column", "code")) or name == "relation" else torch.float32
        inputs.append(torch.zeros((size, schema["widths"][name]), dtype=dtype))
        if axis:
            dynamic[name] = {0: axis}

    MODEL_PATH.parent.mkdir(parents=True, exist_ok=True)
    with torch.no_grad():
        torch.onnx.export(network, tuple(inputs), MODEL_PATH, input_names=list(names),
                          output_names=["scores"], dynamic_axes=dynamic, opset_version=17, dynamo=False)
    model = onnx.load(MODEL_PATH)
    onnx.helper.set_model_props(model, {"model": "Epsilon-Prism v760", "source_sha256": RELEASE_SHA256})
    onnx.checker.check_model(model)
    onnx.save(model, MODEL_PATH)


if __name__ == "__main__":
    export(Path(sys.argv[1]), Path(sys.argv[2]))
