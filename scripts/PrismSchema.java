import com.epsilon.ai.model.MahjongTileRelation;
import com.epsilon.prism.input.InputSchema;
import com.epsilon.prism.input.InputSchema.*;
import com.epsilon.prism.input.FieldSpec;
import com.epsilon.prism.input.TokenLayout;
import com.google.gson.Gson;
import java.util.*;

class PrismSchema {
    static <E extends Enum<E> & BoundedField> List<Object> pack(TokenLayout<E> layout, E[] fields) {
        var embedded = new ArrayList<Integer>();
        var flags = new ArrayList<Integer>();
        var offsets = new ArrayList<Integer>();
        for (E field : fields) {
            for (int i = 0; i < field.spec().repeats(); i++) {
                int column = layout.column(field, i);
                if (field.spec().coding() == FieldSpec.Coding.FLAG) {
                    flags.add(column);
                } else {
                    embedded.add(column);
                    offsets.add(layout.columnOffsets()[column]);
                }
            }
        }
        return List.of(embedded, offsets, flags);
    }

    public static void main(String[] args) {
        var relations = new LinkedHashMap<String, Integer>();
        for (var field : RelationAttribute.values()) {
            relations.put(field.name(), InputSchema.RELATION.column(field, 0));
        }
        var widths = new LinkedHashMap<String, Integer>();
        for (var tensor : Tensor.values()) widths.put(tensor.name().toLowerCase(Locale.ROOT), tensor.width());
        System.out.println(new Gson().toJson(Map.of(
            "fingerprint", InputSchema.fingerprint(),
            "packs", List.of(
                pack(InputSchema.ROUND, RoundField.values()),
                pack(InputSchema.SEAT, SeatField.values()),
                pack(InputSchema.TILE, TileField.values()),
                pack(InputSchema.EVENT, EventField.values()),
                pack(InputSchema.TRANSITION, TransitionField.values())),
            "widths", widths,
            "tileRelations", MahjongTileRelation.relationIds(),
            "relations", relations,
            "mainTile", InputSchema.TRANSITION.column(TransitionField.MAIN_TILE),
            "callDiscard", InputSchema.TRANSITION.column(TransitionField.CALL_DISCARD)
        )));
    }
}
