package com.xmahjong.helper.ai;

import com.epsilon.core.Action;
import com.epsilon.core.GameState;
import com.epsilon.engine.EngineDecisionKind;
import com.epsilon.prism.Limits;
import com.epsilon.prism.core.Greedy;
import com.epsilon.prism.input.BatchPlan;
import com.epsilon.prism.input.HostBatch;
import com.epsilon.prism.input.InputWriter;
import com.epsilon.prism.input.Tokenizer;
import com.epsilon.prism.observe.Observation;
import com.epsilon.prism.observe.ObservationArena;
import com.epsilon.prism.observe.ObservationWriter;
import com.epsilon.prism.policy.Prior;
import com.epsilon.prism.policy.PriorSettings;
import java.nio.ByteBuffer;
import java.util.List;

/** Owns reusable observation buffers and the priors for the last encoded decision. */
final class PrismEncoder {
    private final ObservationArena arena = new ObservationArena(512);
    private final ObservationWriter observationWriter = new ObservationWriter();
    private final Observation observation = new Observation();
    private final InputWriter inputWriter = new InputWriter();
    private final Tokenizer tokenizer = new Tokenizer();
    private final HostBatch batch;

    PrismEncoder() {
        var capacity = new BatchPlan.Capacity(1, Limits.MAX_EVENT_TOKENS,
                Limits.MAX_TRANSITIONS, Limits.MAX_LEGAL_ACTIONS);
        batch = new HostBatch(capacity, ByteBuffer.allocateDirect(BatchPlan.maxBytes(capacity)));
    }

    HostBatch encode(GameState state, int seat, List<Action> legal) {
        var publicState = state.publicObservation(seat);
        var kind = EngineDecisionKind.of(publicState, legal);
        arena.clear();
        int location = observationWriter.capture(publicState, kind, legal, arena);
        observation.bind(arena.words(), location);
        batch.plan().clear();
        if (batch.plan().add(observation) != 0) throw new IllegalStateException("Invalid Prism batch");
        batch.plan().seal();
        tokenizer.write(observation, inputWriter.bind(batch, 0));
        return batch;
    }

    List<Integer> rank(List<Action> legal, float[] scores) {
        if (legal.size() != scores.length) throw new IllegalArgumentException("Misaligned scores");
        var prior = prior(legal);
        var order = new java.util.ArrayList<Integer>(scores.length);
        for (int i = 0; i < scores.length; i++) order.add(i);
        order.sort((a, b) -> a.equals(b) ? 0 : Greedy.before(a, b, scores, prior) ? -1 : 1);
        return order;
    }

    private float[] prior(List<Action> legal) {
        float[] shanten = new float[legal.size()];
        float[] ukeire = new float[legal.size()];
        for (int index = 0; index < legal.size(); index++) {
            shanten[index] = batch.priorShanten(index);
            ukeire[index] = batch.priorUkeire(index);
        }
        return Prior.compute(legal, shanten, ukeire, new PriorSettings(4.0, 0.05));
    }
}
