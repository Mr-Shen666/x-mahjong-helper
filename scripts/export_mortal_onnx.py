#!/usr/bin/env python3
"""
Export a Mortal v4 PyTorch checkpoint (default: shinkuan/Mortal_20240308 model_v4_20240308_best_min.pth)
to an optimized ONNX model for Android ONNX Runtime.

Input:  obs  float32[1, 1012, 34]
Output: va   float32[1, 47]  (va[:, 0:1] = V, va[:, 1:47] = A for the 46 Mortal actions)
"""

import argparse
import os
import urllib.request
from functools import partial

import torch
from torch import Tensor, nn

DEFAULT_HF_URL = (
    "https://huggingface.co/shinkuan/Mortal_20240308/resolve/main/model_v4_20240308_best_min.pth"
)
ACTION_SPACE = 46


def obs_channels_for_version(version: int) -> int:
    return {1: 938, 2: 942, 3: 934, 4: 1012}[version]


class ChannelAttention(nn.Module):
    def __init__(self, channels: int, ratio: int = 16, actv_builder=nn.ReLU, bias: bool = True):
        super().__init__()
        self.shared_mlp = nn.Sequential(
            nn.Linear(channels, channels // ratio, bias=bias),
            actv_builder(),
            nn.Linear(channels // ratio, channels, bias=bias),
        )

    def forward(self, x: Tensor) -> Tensor:
        avg_out = self.shared_mlp(x.mean(-1))
        max_out = self.shared_mlp(x.amax(-1))
        weight = (avg_out + max_out).sigmoid()
        return weight.unsqueeze(-1) * x


class ResBlock(nn.Module):
    def __init__(
        self,
        channels: int,
        *,
        norm_builder=nn.Identity,
        actv_builder=nn.ReLU,
        pre_actv: bool = False,
    ):
        super().__init__()
        self.pre_actv = pre_actv
        if pre_actv:
            self.res_unit = nn.Sequential(
                norm_builder(),
                actv_builder(),
                nn.Conv1d(channels, channels, kernel_size=3, padding=1, bias=False),
                norm_builder(),
                actv_builder(),
                nn.Conv1d(channels, channels, kernel_size=3, padding=1, bias=False),
            )
        else:
            self.res_unit = nn.Sequential(
                nn.Conv1d(channels, channels, kernel_size=3, padding=1, bias=False),
                norm_builder(),
                actv_builder(),
                nn.Conv1d(channels, channels, kernel_size=3, padding=1, bias=False),
                norm_builder(),
            )
            self.actv = actv_builder()
        self.ca = ChannelAttention(channels, actv_builder=actv_builder, bias=True)

    def forward(self, x: Tensor) -> Tensor:
        out = self.res_unit(x)
        out = self.ca(out)
        out = out + x
        if not self.pre_actv:
            out = self.actv(out)
        return out


class ResNet(nn.Module):
    def __init__(
        self,
        in_channels: int,
        conv_channels: int,
        num_blocks: int,
        *,
        norm_builder=nn.Identity,
        actv_builder=nn.ReLU,
        pre_actv: bool = False,
    ):
        super().__init__()
        blocks = [
            ResBlock(
                conv_channels,
                norm_builder=norm_builder,
                actv_builder=actv_builder,
                pre_actv=pre_actv,
            )
            for _ in range(num_blocks)
        ]
        layers = [nn.Conv1d(in_channels, conv_channels, kernel_size=3, padding=1, bias=False)]
        if pre_actv:
            layers += [*blocks, norm_builder(), actv_builder()]
        else:
            layers += [norm_builder(), actv_builder(), *blocks]
        layers += [
            nn.Conv1d(conv_channels, 32, kernel_size=3, padding=1),
            actv_builder(),
            nn.Flatten(),
            nn.Linear(32 * 34, 1024),
        ]
        self.net = nn.Sequential(*layers)

    def forward(self, x: Tensor) -> Tensor:
        return self.net(x)


class Brain(nn.Module):
    def __init__(self, *, conv_channels: int, num_blocks: int, version: int = 4):
        super().__init__()
        self.version = version
        in_channels = obs_channels_for_version(version)
        if version in (3, 4):
            norm_builder = partial(nn.BatchNorm1d, conv_channels, momentum=0.01, eps=1e-3)
        else:
            norm_builder = partial(nn.BatchNorm1d, conv_channels, momentum=0.01)
        actv_builder = partial(nn.Mish, inplace=False)
        self.encoder = ResNet(
            in_channels=in_channels,
            conv_channels=conv_channels,
            num_blocks=num_blocks,
            norm_builder=norm_builder,
            actv_builder=actv_builder,
            pre_actv=(version >= 2),
        )
        self.actv = actv_builder()

    def forward(self, obs: Tensor) -> Tensor:
        return self.actv(self.encoder(obs))


class MortalV4OnnxWrapper(nn.Module):
    """Wraps Brain + DQN v4 linear head into a single clean ONNX graph."""

    def __init__(self, brain: Brain, dqn_linear: nn.Linear):
        super().__init__()
        self.brain = brain
        self.dqn_net = dqn_linear

    def forward(self, obs: Tensor) -> Tensor:
        phi = self.brain(obs)
        return self.dqn_net(phi)


def download_if_needed(url: str, dest: str) -> None:
    if os.path.exists(dest) and os.path.getsize(dest) > 1_000_000:
        print(f"Using cached checkpoint: {dest}")
        return
    os.makedirs(os.path.dirname(os.path.abspath(dest)), exist_ok=True)
    print(f"Downloading {url} -> {dest} ...")
    req = urllib.request.Request(url, headers={"User-Agent": "XMahjongHelperBuilder/1.0"})
    with urllib.request.urlopen(req, timeout=300) as resp, open(dest, "wb") as f:
        while True:
            chunk = resp.read(1024 * 1024)
            if not chunk:
                break
            f.write(chunk)
    print(f"Downloaded {os.path.getsize(dest) / (1024 * 1024):.1f} MB")


def main() -> None:
    parser = argparse.ArgumentParser(description="Export Mortal v4 .pth to ONNX for Android")
    parser.add_argument(
        "--pth", default="model_v4_20240308_best_min.pth", help="Path to .pth checkpoint"
    )
    parser.add_argument("--url", default=DEFAULT_HF_URL, help="Download URL if --pth is missing")
    parser.add_argument(
        "--out",
        default="android/app/src/main/assets/mortal_v4.onnx",
        help="Output ONNX file path",
    )
    parser.add_argument(
        "--no-quantize",
        action="store_true",
        help="Skip INT8 dynamic quantization (keeps full FP32 weights)",
    )
    args = parser.parse_args()

    download_if_needed(args.url, args.pth)

    print(f"Loading checkpoint {args.pth} ...")
    state = torch.load(args.pth, map_location="cpu", weights_only=True)
    cfg = state.get("config", {})
    version = cfg.get("control", {}).get("version", 4)
    num_blocks = cfg.get("resnet", {}).get("num_blocks", 54)
    conv_channels = cfg.get("resnet", {}).get("conv_channels", 256)
    print(f"Detected Mortal v{version}: conv_channels={conv_channels}, num_blocks={num_blocks}")
    assert version == 4, f"Expected Mortal v4 checkpoint, got v{version}"

    brain = Brain(conv_channels=conv_channels, num_blocks=num_blocks, version=version).eval()
    brain.load_state_dict(state["mortal"])

    dqn_linear = nn.Linear(1024, 1 + ACTION_SPACE).eval()
    dqn_state = state["current_dqn"]
    dqn_linear.load_state_dict(
        {"weight": dqn_state["net.weight"], "bias": dqn_state["net.bias"]}
    )

    wrapper = MortalV4OnnxWrapper(brain, dqn_linear).eval()

    os.makedirs(os.path.dirname(os.path.abspath(args.out)), exist_ok=True)
    fp32_path = args.out if args.no_quantize else args.out + ".fp32.onnx"

    dummy_obs = torch.zeros(1, obs_channels_for_version(version), 34, dtype=torch.float32)
    print(f"Exporting FP32 ONNX -> {fp32_path} ...")
    with torch.inference_mode():
        torch.onnx.export(
            wrapper,
            (dummy_obs,),
            fp32_path,
            input_names=["obs"],
            output_names=["va"],
            opset_version=17,
            do_constant_folding=True,
            external_data=False,
        )

    if not args.no_quantize:
        from onnxruntime.quantization import QuantType, quantize_dynamic

        # Only dynamically quantize Linear (MatMul/Gemm) layers, keeping 1D Conv layers in FP32:
        # ARM ONNX Runtime lacks fast 1D ConvInteger kernels and 40-block ResNet uint8 Conv
        # quantization introduces cumulative Q-value drift while running slower than NEON FP32.
        print(f"Quantizing ONNX Linear heads (MatMul/Gemm QUInt8) -> {args.out} ...")
        quantize_dynamic(
            model_input=fp32_path,
            model_output=args.out,
            op_types_to_quantize=["MatMul", "Gemm"],
            weight_type=QuantType.QUInt8,
        )
        os.remove(fp32_path)

    size_mb = os.path.getsize(args.out) / (1024 * 1024)
    print(f"Done! Exported ONNX model: {args.out} ({size_mb:.1f} MB)")


if __name__ == "__main__":
    main()
