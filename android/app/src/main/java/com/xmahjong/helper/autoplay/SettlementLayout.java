package com.xmahjong.helper.autoplay;

import com.xmahjong.helper.autoplay.SettlementPolicy.Target;

/** Sample the centered 16:9 game canvas, independently of WebView size or letterboxing. */
final class SettlementLayout {
    interface Pixels { int color(int x, int y); }
    private final Pixels pixels;
    private final int width, height;
    private final float scale, left, top;

    SettlementLayout(int width, int height, Pixels pixels) {
        this.width = width;
        this.height = height;
        this.pixels = pixels;
        scale = Math.min(width / 1536f, height / 864f);
        left = (width - 1536 * scale) / 2;
        top = (height - 864 * scale) / 2;
    }

    private enum Tone { WHITE, GOLD, BLUE, CYAN, INK }

    private float coverage(Tone tone, int x, int y, int w, int h) {
        int hits = 0;
        for (int i = 0; i < 24; i++) {
            for (int j = 0; j < 12; j++) {
                int rgb = pixels.color((int)(left + scale * (x + (i + .5f) * w / 24)),
                        (int)(top + scale * (y + (j + .5f) * h / 12)));
                int r = (rgb >> 16) & 255, g = (rgb >> 8) & 255, b = rgb & 255;
                boolean match = switch (tone) {
                    case WHITE -> Math.min(r, Math.min(g, b)) > 165;
                    case GOLD -> r > 205 && g > 155 && b < 175;
                    case BLUE -> b > 115 && b - r > 58 && g < 145;
                    case CYAN -> g > 145 && b > 160 && r < 100;
                    case INK -> r < 160 && g < 110 && b < 110;
                };
                if (match) hits++;
            }
        }
        return hits / 288f;
    }

    private Target at(String page, int x, int y) {
        return new Target(page, page, (left + scale * x) / width, (top + scale * y) / height);
    }

    Target detect() {
        if (scale < .4f) return null;
        // Two isolated white glyphs of 終局. Reject bright backgrounds and faded transitions.
        for (int x : new int[]{710, 754}) {
            float white = coverage(Tone.WHITE, x, 48, 42, 44);
            if (white < .10f || white > .48f) return null;
        }
        if (coverage(Tone.WHITE, 710, 95, 86, 25) > .04f) return null;
        boolean gold = coverage(Tone.GOLD, 1300, 766, 192, 50) > .68f;
        boolean banner = coverage(Tone.GOLD, 640, 158, 275, 76) > .09f;
        if (banner && !gold) {
            // Dismiss in the empty part of the reward overlay, away from items and buttons.
            return coverage(Tone.GOLD, 640, 160, 126, 72) > .08f
                    && coverage(Tone.GOLD, 780, 160, 126, 72) > .08f
                    ? at("bonus", 475, 426) : null;
        }
        if (!gold || coverage(Tone.INK, 1364, 775, 64, 32) < .07f) return null;
        float blue = coverage(Tone.BLUE, 1074, 766, 190, 50);
        if (blue > .60f && coverage(Tone.GOLD, 1100, 774, 140, 34) > .025f) {
            return at("replay", 1170, 791);
        }
        // Never fall through to the yellow exit while the replay button fades in.
        if (blue > .03f) return null;
        if (coverage(Tone.WHITE, 785, 203, 230, 68) > .055f
                && coverage(Tone.WHITE, 854, 366, 201, 65) > .055f)
            return at("scores", 1396, 791);
        if (coverage(Tone.CYAN, 1135, 366, 114, 190) > .025f
                && coverage(Tone.CYAN, 1250, 355, 190, 90) > .012f)
            return at("points", 1396, 791);
        return null;
    }
}
