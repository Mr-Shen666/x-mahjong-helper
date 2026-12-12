package com.xmahjong.helper.ai;

import ai.onnxruntime.*;
import com.epsilon.prism.input.HostBatch;
import com.epsilon.prism.input.InputSchema;
import com.epsilon.prism.input.InputSchema.Tensor;
import java.nio.*;
import java.util.HashMap;
import java.util.Locale;
import java.util.Map;

/** Single-observation v760 adapter. Owns one validated ONNX session. */
public final class PrismInference implements AutoCloseable {
    private static final String SOURCE =
            "d1c269fbbd4153ec4840fe3950cbd62fd14874bbdd263ebd377c7ae38cc48239";
    private final OrtEnvironment env;
    private final OrtSession session;

    public static PrismInference open(OrtEnvironment env, String path, OrtSession.SessionOptions options)
            throws OrtException {
        var session = env.createSession(path, options);
        try {
            return new PrismInference(env, session);
        } catch (OrtException | RuntimeException | Error failure) {
            session.close();
            throw failure;
        }
    }

    @Override
    public void close() throws OrtException {
        session.close();
    }

    private PrismInference(OrtEnvironment env, OrtSession session) throws OrtException {
        this.env = env;
        this.session = session;
        var metadata = session.getMetadata().getCustomMetadata();
        if (!"Epsilon-Prism v760".equals(metadata.get("model"))
                || !SOURCE.equals(metadata.get("source_sha256"))) {
            throw new IllegalArgumentException("Prism checkpoint mismatch");
        }
        var inputs = new HashMap<>(session.getInputInfo());
        for (Tensor field : Tensor.values()) {
            if (field == Tensor.ROW_COLUMN) continue;
            int rows = switch (field.axis()) {
                case ROW -> 1;
                case SEAT -> 4;
                case TILE -> 34;
                default -> -1;
            };
            var type = switch (field.element()) {
                case U8, I32 -> OnnxJavaType.INT64;
                case BF16, FP32 -> OnnxJavaType.FLOAT;
            };
            String name = name(field);
            requireTensor(inputs.remove(name), name, type, rows, field.width());
        }
        var outputs = session.getOutputInfo();
        if (!inputs.isEmpty() || outputs.size() != 1) {
            throw new IllegalArgumentException("Unexpected Prism inputs or outputs");
        }
        requireTensor(outputs.get("scores"), "scores", OnnxJavaType.FLOAT, -1);
    }

    private static void requireTensor(NodeInfo node, String name, OnnxJavaType type, long... shape) {
        if (node == null || !(node.getInfo() instanceof TensorInfo info)
                || info.type != type || !java.util.Arrays.equals(info.getShape(), shape)) {
            throw new IllegalArgumentException("Invalid v760 tensor: " + name + " " + node);
        }
    }

    private static String name(Tensor field) {
        return field.name().toLowerCase(Locale.ROOT);
    }

    private OnnxTensor tensor(HostBatch batch, Tensor field) throws OrtException {
        var plan = batch.plan();
        int rows = plan.count(field.axis());
        int count = Math.multiplyExact(rows, field.width());
        long[] shape = {rows, field.width()};
        var bytes = batch.blob().duplicate().order(ByteOrder.LITTLE_ENDIAN);
        bytes.position(plan.offset(field));
        switch (field.element()) {
            case U8, I32 -> {
                long[] values = new long[count];
                boolean unsigned = field.element() == InputSchema.Element.U8;
                for (int i = 0; i < count; i++) values[i] = unsigned ? bytes.get() & 255 : bytes.getInt();
                return OnnxTensor.createTensor(env, LongBuffer.wrap(values), shape);
            }
            case BF16 -> {
                float[] values = new float[count];
                for (int i = 0; i < count; i++) values[i] = Float.intBitsToFloat(bytes.getShort() << 16);
                return OnnxTensor.createTensor(env, FloatBuffer.wrap(values), shape);
            }
            case FP32 -> {
                FloatBuffer values = bytes.asFloatBuffer();
                values.limit(count);
                return OnnxTensor.createTensor(env, values, shape);
            }
            default -> throw new IllegalArgumentException("Unsupported field " + field);
        }
    }

    public float[] scores(HostBatch batch) throws OrtException {
        Map<String, OnnxTensor> inputs = new HashMap<>();
        try {
            for (Tensor field : Tensor.values()) {
                if (field != Tensor.ROW_COLUMN) inputs.put(name(field), tensor(batch, field));
            }
            try (var result = session.run(inputs)) {
                float[] scores = (float[]) result.get(0).getValue();
                if (scores.length != batch.plan().count(InputSchema.Axis.ACTION)) {
                    throw new IllegalStateException("Prism action count mismatch");
                }
                for (float score : scores) {
                    if (!Float.isFinite(score)) throw new IllegalStateException("Non-finite Prism score");
                }
                return scores;
            }
        } finally {
            for (var input : inputs.values()) input.close();
        }
    }
}
