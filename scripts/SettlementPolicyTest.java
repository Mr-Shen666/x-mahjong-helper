package com.xmahjong.helper.autoplay;

import java.util.Arrays;
import com.xmahjong.helper.autoplay.SettlementPolicy.Target;

public class SettlementPolicyTest {
    static long now;
    static Target line(String label, float y) { return new Target("", label, .72f, y); }
    static Target page(Target... lines) { return SettlementPolicy.classify(Arrays.asList(lines)); }
    static void check(boolean ok) { if (!ok) throw new AssertionError(); }
    static void verifyTap(SettlementPolicy policy, Target t, String kind) {
        now += 2500;
        check(t != null && kind.equals(t.page));
        check(policy.accept(t, now) == null && policy.accept(t, now) == null && policy.accept(t, now) == t);
        for (int i = 0; i < 5; i++) check(policy.accept(t, now) == null);
    }
    public static void main(String[] args) {
        Target ok = line("确认", .85f), reward = line("获得奖励", .2f);
        Target rank = line("段位分变化", .35f), replay = line("开启下一局", .9f);
        check(page(ok) == null);
        check(page(reward, rank, ok) == null);
        check(page(reward, ok, replay) == null);
        check(page(replay, line("是否消耗", .4f)) == null);
        check(page(replay, replay) == null);
        check(page(line("开启下一局", .2f)) == null);
        check(page(line("返回大厅", .9f)) == null);
        check(page(line("点击开启下一局", .9f)) == null);
        SettlementPolicy policy = new SettlementPolicy();
        check(policy.accept(page(rank, ok), now) == null);
        check(policy.accept(page(rank, line("确认", .75f)), now) == null);
        check(policy.accept(null, now) == null);
        verifyTap(policy, page(reward, line("领取", .8f)), "reward");
        verifyTap(policy, page(rank, ok), "rank");
        verifyTap(policy, page(replay, line("返回大厅", .9f)), "replay");
        for (int i=0; i<5; i++) check(policy.accept(page(rank, ok), now) == null);
        verifyTap(new SettlementPolicy(), page(line("再来一场", .85f)), "replay");
        check(page(line("再來一場", .92f), line("確認", .92f)).page.equals("replay"));
        check(page(line("再來一場", .92f), line("購買", .5f)) == null);
        for (int game = 0; game < 10000; game++) {
            policy = new SettlementPolicy();
            for (int i = 0; i < 3; i++) verifyTap(policy, page(rank, ok), "rank");
            now += 3000;
            for (int i = 0; i < 5; i++) check(policy.accept(page(rank, ok), now) == null);
            verifyTap(policy, page(replay), "replay");
            now += 3000;
            for (int i = 0; i < 5; i++) check(policy.accept(page(replay), now) == null);
        }
        System.out.println("Settlement policy checks passed");
    }
}
