package com.xmahjong.helper.autoplay;

import java.awt.RenderingHints;
import java.awt.image.BufferedImage;
import java.io.File;
import java.util.List;
import javax.imageio.ImageIO;

/** Pass four local images in order: results, points, reward popup, replay. */
public class SettlementLayoutTest {
    public static void main(String[] args) throws Exception {
        String[] expected = {"scores", "points", "bonus", "replay"};
        for (int[] size : new int[][]{{1536,864},{1280,720},{960,540},{1280,576},{1024,768},{800,450}}) {
            int w = size[0], h = size[1];
            SettlementPolicy policy = new SettlementPolicy();
            for (int i = 0; i < expected.length; i++) {
                BufferedImage frame = new BufferedImage(w, h, BufferedImage.TYPE_INT_RGB);
                SettlementLayout layout = new SettlementLayout(w, h, frame::getRGB);
                if (layout.detect() != null) throw new AssertionError("empty");
                var g = frame.createGraphics();
                g.setRenderingHint(RenderingHints.KEY_INTERPOLATION, RenderingHints.VALUE_INTERPOLATION_BILINEAR);
                int cw = Math.min(w, h * 16 / 9), ch = Math.min(h, w * 9 / 16);
                g.drawImage(ImageIO.read(new File(args[i])), (w-cw)/2, (h-ch)/2, cw, ch, null);
                g.dispose();
                var target = layout.detect();
                if (target == null || !target.page.equals(expected[i]))
                    throw new AssertionError(w + "x" + h + " " + expected[i]);
                if (SettlementPolicy.classify(List.of(SettlementPolicyTest.line("是否購買", .4f)), target) != null)
                    throw new AssertionError("dialog");
                SettlementPolicyTest.verifyTap(policy, SettlementPolicy.classify(List.of(), target), expected[i]);
                System.out.printf("%dx%d %s %.0f %.0f%n", w,h,target.page,target.x*w,target.y*h);
            }
        }
    }
}
