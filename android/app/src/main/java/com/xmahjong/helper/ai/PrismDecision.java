package com.xmahjong.helper.ai;

import com.epsilon.core.Action;
import com.epsilon.core.GameState;
import com.epsilon.core.Hand;
import com.epsilon.core.Meld;
import com.epsilon.core.Tile;
import com.epsilon.core.TurnEvent;
import com.epsilon.engine.ActionGenerator;
import com.epsilon.engine.EngineActionBuffer;
import com.epsilon.engine.MahjongTransition;
import com.epsilon.engine.PostCallDiscards;
import com.epsilon.prism.input.HostBatch;
import com.epsilon.replay.TileNotation;
import com.google.gson.JsonArray;
import com.google.gson.JsonObject;
import com.google.gson.JsonParser;
import java.util.List;

/** Reconstructs Epsilon's public state from the helper's MJAI event stream. */
public final class PrismDecision {
    private final PrismEncoder encoder = new PrismEncoder();
    private final GameState state = new GameState();
    private final MahjongTransition transition = new MahjongTransition(state);
    private final ActionGenerator generator = new ActionGenerator();
    private final EngineActionBuffer actions = new EngineActionBuffer();
    private final boolean[] riichi = new boolean[4];
    private int seat = -1;
    private boolean started;
    private boolean drew;
    private boolean pendingRon;
    private boolean fresh;
    private Meld postCall;
    private int pendingKan = -1;
    private boolean delayedKanDora;

    public void reset() {
        seat = -1;
        started = false;
        fresh = false;
    }

    public boolean accept(String packet) {
        var input = JsonParser.parseString(packet).getAsJsonObject();
        if (input.get("seat").isJsonNull()) {
            reset();
            return false;
        }
        int nextSeat = input.get("seat").getAsInt();
        if (seat != nextSeat) {
            reset();
            seat = nextSeat;
        }
        for (var event : input.getAsJsonArray("events")) {
            apply(event.getAsJsonObject());
        }
        return started && fresh;
    }

    private void apply(JsonObject event) {
        String type = event.get("type").getAsString();
        if (type.equals("start_game") || type.equals("end_game") || type.equals("end_kyoku")
                || type.equals("hora") || type.equals("ryukyoku")) {
            started = false;
            fresh = false;
            return;
        }
        if (type.equals("start_kyoku")) {
            startRound(event);
            return;
        }
        if (!started) return;
        if (type.equals("dora")) {
            reveal(event.get("dora_marker").getAsString());
            return;
        }
        if (type.equals("none")) return;
        int actor = event.get("actor").getAsInt();
        if (type.equals("reach")) {
            riichi[actor] = true;
            if (actor == seat) fresh = false;
            return;
        }
        if (type.equals("reach_accepted")) {
            transition.commitRiichiPayment(actor);
            return;
        }

        if (pendingRon) state.enterTemporaryFuriten(seat);
        pendingRon = false;
        if (pendingKan >= 0) {
            transition.beginReconstructionRinshan(pendingKan, delayedKanDora);
            pendingKan = -1;
        }
        switch (type) {
            case "tsumo" -> {
                int draw = actor == seat ? addableTile(state.hand(seat), event.get("pai").getAsString()) : -1;
                boolean rinshan = state.turnEvent() instanceof TurnEvent.Draw previous && previous.isRinshanDraw();
                transition.reconstructDraw(actor, draw, rinshan);
                drew = true;
                postCall = null;
                fresh = actor == seat;
            }
            case "dahai" -> {
                String tile = event.get("pai").getAsString();
                int id = TileNotation.parseTileType(tile);
                boolean red = TileNotation.isRed(tile);
                boolean tsumogiri = event.get("tsumogiri").getAsBoolean();
                Action action = riichi[actor] ? Action.riichiDahai(id, red, tsumogiri)
                        : Action.dahai(id, red, tsumogiri);
                riichi[actor] = false;
                transition.reconstructDiscard(actor, action, drew, actor == seat);
                drew = false;
                postCall = null;
                fresh = actor != seat;
                checkRon();
            }
            case "chi", "pon", "daiminkan", "ankan", "kakan" -> meld(type, actor, event);
            default -> throw new IllegalArgumentException("Unexpected MJAI event " + type);
        }
    }

    private void startRound(JsonObject event) {
        started = false;
        fresh = false;
        postCall = null;
        pendingRon = false;
        pendingKan = -1;
        drew = false;
        java.util.Arrays.fill(riichi, false);
        if (event.get("num_players").getAsInt() != 4) return;
        var scores = event.getAsJsonArray("scores");
        for (int s = 0; s < 4; s++) state.setScore(s, scores.get(s).getAsInt());
        int round = (TileNotation.parseTileType(event.get("bakaze").getAsString()) - Tile.TON) * 4
                + event.get("kyoku").getAsInt() - 1;
        state.startRoundForReconstruction(round, event.get("oya").getAsInt(),
                event.get("honba").getAsInt(), event.get("kyotaku").getAsInt());
        state.initializeWallForReconstruction(new int[0], 52);
        reveal(event.get("dora_marker").getAsString());
        JsonArray hand = event.getAsJsonArray("tehais").get(seat).getAsJsonArray();
        if (hand.size() != 13) return;
        for (var tile : hand) {
            Hand own = state.hand(seat);
            own.addPhysicalTile(addableTile(own, tile.getAsString()));
        }
        started = true;
    }

    private void reveal(String tile) {
        state.revealDoraIndicator(TileNotation.parseTileType(tile), TileNotation.isRed(tile));
    }

    private void meld(String type, int actor, JsonObject event) {
        var consumed = event.getAsJsonArray("consumed");
        var hand = state.hand(actor);
        int[] removed;
        Meld meld;
        if (type.equals("ankan") || type.equals("kakan")) {
            boolean added = type.equals("kakan");
            String tile = added ? event.get("pai").getAsString() : consumed.get(0).getAsString();
            int id = TileNotation.parseTileType(tile);
            boolean red = added ? TileNotation.isRed(tile) : hasRed(consumed);
            meld = added ? Meld.kakan(hand.requirePon(id), red) : Meld.ankan(id, red);
            removed = actor != seat ? new int[0] : added
                    ? new int[] {hand.physicalTileId(id, red, 0)} : physicalTiles(hand, consumed);
            transition.applyReconstructedMeld(actor, meld, removed, actor == seat);
            transition.recordKanAttempt(actor, id, red, added ? TurnEvent.KanKind.KAKAN : TurnEvent.KanKind.ANKAN);
            pendingKan = actor;
            delayedKanDora = added;
            postCall = null;
            drew = false;
            fresh = actor != seat;
            checkRon();
            return;
        }

        String called = event.get("pai").getAsString();
        int tile = TileNotation.parseTileType(called);
        var aka = Meld.AkaSource.forCall(TileNotation.isRed(called), hasRed(consumed));
        int target = event.get("target").getAsInt();
        var relative = Meld.RelativeSource.fromPlayerOffset(state.getRelativePosition(actor, target));
        meld = switch (type) {
            case "chi" -> Meld.chi(Math.min(tile, Math.min(
                    TileNotation.parseTileType(consumed.get(0).getAsString()),
                    TileNotation.parseTileType(consumed.get(1).getAsString()))), tile, aka);
            case "pon" -> Meld.pon(tile, relative, aka);
            case "daiminkan" -> Meld.daiminkan(tile, relative, aka);
            default -> throw new IllegalArgumentException(type);
        };
        removed = actor == seat ? physicalTiles(hand, consumed) : new int[0];
        transition.applyReconstructedMeld(actor, meld, removed, actor == seat);
        boolean kan = type.equals("daiminkan");
        if (kan) transition.beginReconstructionRinshan(actor, true);
        postCall = kan ? null : meld;
        drew = false;
        fresh = !kan && actor == seat;
    }

    private void checkRon() {
        if (fresh && state.turnEvent() instanceof TurnEvent.ResponseSource source) {
            var ron = generator.ronStatus(state, seat, source);
            if (ron.createsImmediateFuriten()) state.enterTemporaryFuriten(seat);
            pendingRon = ron.createsFuritenWhenDeclined();
        }
    }

    public List<Action> candidates() {
        fresh = false;
        if (!started) return java.util.Collections.emptyList();
        var last = state.turnEvent();
        if (last instanceof TurnEvent.Draw draw && draw.player() == seat && draw.physicalTileId() >= 0) {
            generator.generateTurnActionsInto(actions, state, seat, draw);
        } else if (last instanceof TurnEvent.ResponseSource source && source.player() != seat) {
            generator.generateResponseActionsInto(actions, state, seat, source);
        } else if (postCall != null && state.getCurrentPlayer() == seat) {
            PostCallDiscards.generateInto(state.hand(seat), postCall, actions);
        } else {
            return java.util.Collections.emptyList();
        }
        return actions.borrowedView();
    }

    public HostBatch encode(List<Action> legal) {
        return encoder.encode(state, seat, legal);
    }

    public List<Integer> rank(List<Action> legal, float[] scores) {
        return encoder.rank(legal, scores);
    }

    public TurnEvent lastEvent() {
        return state.turnEvent();
    }

    public Hand ownHand() {
        return state.hand(seat);
    }

    private static boolean hasRed(JsonArray tiles) {
        for (var tile : tiles) {
            if (TileNotation.isRed(tile.getAsString())) return true;
        }
        return false;
    }

    private static int addableTile(Hand hand, String tile) {
        int type = TileNotation.parseTileType(tile);
        boolean red = TileNotation.isRed(tile);
        for (int copy = 0; copy < 4; copy++) {
            int id = type * 4 + copy;
            if (Tile.isAka(id) == red && !hand.containsPhysicalTile(id)) return id;
        }
        throw new IllegalArgumentException("No free tile identity for " + tile);
    }

    private static int[] physicalTiles(Hand hand, JsonArray tiles) {
        int[] ids = new int[tiles.size()];
        int[] repeats = new int[Tile.NUM_TILE_TYPES];
        for (int i = 0; i < ids.length; i++) {
            String tile = tiles.get(i).getAsString();
            int type = TileNotation.parseTileType(tile);
            boolean red = TileNotation.isRed(tile);
            ids[i] = hand.physicalTileId(type, red, red ? 0 : repeats[type]++);
        }
        return ids;
    }
}
