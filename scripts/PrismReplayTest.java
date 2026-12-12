import ai.onnxruntime.OrtEnvironment;
import ai.onnxruntime.OrtSession;
import com.epsilon.core.Action;
import com.xmahjong.helper.ai.PrismDecision;
import com.xmahjong.helper.ai.PrismInference;
import java.util.Arrays;

public class PrismReplayTest {
    static final String START = """
        {"type":"start_kyoku","num_players":4,"bakaze":"E","kyoku":1,"oya":0,
         "honba":0,"kyotaku":0,"scores":[25000,25000,25000,25000],"dora_marker":"9s",
         "tehais":[["1m","2m","3m","4m","5mr","6m","2p","3p","4p","7s","8s","E","E"],[],[],[]]}
        """;
    static final String DRAW = """
        {"type":"tsumo","actor":0,"pai":"9s"}
        """;
    static final String RESPONSE = """
        {"type":"dahai","actor":0,"pai":"9s","tsumogiri":true},
        {"type":"tsumo","actor":1,"pai":"?"},
        {"type":"dahai","actor":1,"pai":"E","tsumogiri":false}
        """;
    static final String CALL = """
        {"type":"pon","actor":0,"target":1,"pai":"E","consumed":["E","E"]}
        """;

    static boolean feed(PrismDecision state, String events) {
        return state.accept("{\"seat\":0,\"events\":[" + events + "]}");
    }

    static float[] check(PrismInference model, PrismDecision state, String events, Action.Type required, float expected)
            throws Exception {
        if (!feed(state, events)) throw new AssertionError("Missing decision");
        var actions = state.candidates();
        if (actions.stream().noneMatch(a -> a.type() == required)) throw new AssertionError(actions);
        var scores = model.scores(state.encode(actions));
        if (scores.length != actions.size()) throw new AssertionError("Misaligned scores");
        int best = state.rank(actions, scores).get(0);
        // Regression values measured with the v1.1.14 ONNX and the unmodified v760 encoder.
        if (actions.get(best).type() != required || Math.abs(scores[best] - expected) > 1e-4f)
            throw new AssertionError("Unexpected winner: " + actions.get(best) + " " + scores[best]);
        System.out.println(actions + " -> " + Arrays.toString(scores) + " best=" + best);
        if (events.startsWith(START) && required == Action.Type.TSUMO_AGARI) {
            if (actions.stream().noneMatch(a -> a.type() == Action.Type.RIICHI_DAHAI)
                    || actions.stream().noneMatch(a -> a.type() == Action.Type.DAHAI && a.usesAkaTileFromHand()))
                throw new AssertionError("Missing riichi or red five");
        }
        return scores;
    }

    public static void main(String[] args) throws Exception {
        var env = OrtEnvironment.getEnvironment();
        try (var options = new OrtSession.SessionOptions()) {
            options.setIntraOpNumThreads(1);
            try (var model = PrismInference.open(env, args[0], options)) {
                var state = new PrismDecision();
                String opening = START + "," + DRAW;
                check(model, state, opening, Action.Type.TSUMO_AGARI, 1.1282499f);
                var response = check(model, state, RESPONSE, Action.Type.PON, 0.042377833f);
                check(model, state, CALL, Action.Type.DAHAI, 0.039133366f);
                state.reset();
                var replay = check(model, state, opening + "," + RESPONSE, Action.Type.PON, 0.042377833f);
                if (!Arrays.equals(response, replay)) throw new AssertionError("Replay mismatch");
                String kanHand = START.replace("\"1m\",\"2m\",\"3m\"", "\"E\",\"C\",\"C\"");
                check(model, state, kanHand + "," + DRAW.replace("9s", "E"), Action.Type.ANKAN, 0.14263457f);
                check(model, state, """
                        {"type":"ankan","actor":0,"consumed":["E","E","E","E"]},
                        {"type":"dora","dora_marker":"7m"},
                        {"type":"tsumo","actor":0,"pai":"6s"}
                        """, Action.Type.TSUMO_AGARI, 0.275076f);
                if (feed(state, START.replace("\"num_players\":4", "\"num_players\":3") + "," + DRAW))
                    throw new AssertionError("Three-player input accepted");
            }
        }
    }
}
