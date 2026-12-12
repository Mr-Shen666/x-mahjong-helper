package com.xmahjong.helper.autoplay;

import java.util.HashMap;
import java.util.List;
import java.util.Map;

/** Pure screen policy, independent of Android and the OCR engine. */
public final class SettlementPolicy {
    public static final class Target {
        final String page, label;
        final float x, y;
        Target(String page, String label, float x, float y) {
            this.page = page;
            this.label = label;
            this.x = x;
            this.y = y;
        }
    }

    private static final String[] BLOCKED = {"购买", "消耗", "兑换", "充值", "是否", "取消",
        "重连", "邀请", "退出", "匹配中", "网络异常", "选择奖励", "不足", "付费", "请求",
        "友人场", "大会室", "解散", "确认使用", "维护", "断开", "購買", "兌換", "儲值",
        "重連", "邀請", "網路異常", "網絡異常", "選擇獎勵", "付費", "請求", "友人場",
        "大會室", "確認使用", "維護", "斷開"};
    private static final String[] REWARD = {"获得奖励", "对局奖励", "奖励领取", "奖励结算", "获得物品", "獲得獎勵", "對局獎勵", "獎勵領取", "獎勵結算", "獲得物品"};
    private static final String[] RANK = {"段位分", "段位分数", "段位变化", "段位结算", "段位分变化", "段位分數", "段位變化", "段位結算", "段位分變化"};
    private static final String[] REPLAY = {"开启下一局", "下一局", "再来一场", "再来一局", "再来一把", "开始下一局", "再來一場", "再來一局", "再來一把", "開啟下一局", "開始下一局"};
    private static final String[] ADVANCE = {"确认", "确定", "继续", "下一步", "確認", "確定", "繼續"};

    private static boolean oneOf(String value, String[] options) {
        for (String option : options) if (option.equals(value)) return true;
        return false;
    }

    static Target classify(List<Target> lines) {
        return classify(lines, null);
    }

    static Target classify(List<Target> lines, Target visual) {
        boolean reward = false, rank = false;
        for (Target line : lines) {
            for (String word : BLOCKED) if (line.label.contains(word)) return null;
            if (line.y < .60f) {
                reward |= oneOf(line.label, REWARD);
                rank |= oneOf(line.label, RANK);
            }
        }
        if (reward && rank) return null;
        if (visual != null && "bonus".equals(visual.page)) return visual;
        Target chosen = null;
        for (Target line : lines) {
            if (line.y < .60f || line.y > .98f || line.x < .10f || line.x > .97f) continue;
            String page;
            if (oneOf(line.label, REPLAY)) {
                if (reward || rank) return null; // underlying button behind an overlay
                page = "replay";
            } else if (reward && (oneOf(line.label, ADVANCE) || "领取".equals(line.label) || "領取".equals(line.label))) {
                page = "reward";
            } else if (rank && oneOf(line.label, ADVANCE)) {
                page = "rank";
            } else continue;
            if (chosen != null) return null;
            chosen = new Target(page, line.label, line.x, line.y);
        }
        if (visual == null) return chosen;
        if ("replay".equals(visual.page) && (reward || rank)) return null;
        if (chosen != null && "replay".equals(chosen.page) != "replay".equals(visual.page)) return null;
        return visual;
    }

    private final Map<String, Integer> attempts = new HashMap<>();
    private Target anchor;
    private int stable;
    private long retryAt;

    Target accept(Target next, long now) {
        if (attempts.containsKey("replay") || next == null || now < retryAt
                || attempts.getOrDefault(next.page, 0) >= 3) {
            anchor = null;
            stable = 0;
            return null;
        }
        if (anchor == null || !anchor.page.equals(next.page) || !anchor.label.equals(next.label)
                || Math.abs(anchor.x - next.x) > .012f || Math.abs(anchor.y - next.y) > .012f) {
            anchor = next;
            stable = 1;
            return null;
        }
        if (++stable < 3) return null;
        attempts.merge(next.page, 1, Integer::sum);
        retryAt = now + 1800L;
        anchor = null;
        stable = 0;
        return next;
    }
}
