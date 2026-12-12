package net.talkbubbles.accessor;

import java.util.List;

/**
 * Compile-only copy of Talk Bubbles' interface (talkbubbles 1.1.0), so the compat mixin can
 * implement it. build.cjs leaves net/talkbubbles out of the jar: at runtime the real one is used.
 */
public interface AbstractClientPlayerEntityAccessor {
    void talkBubbles$setChatText(List<String> text, int currentAge, int width, int height);

    List<String> talkBubbles$getChatText();

    int talkBubbles$getOldAge();

    int talkBubbles$getWidth();

    int talkBubbles$getHeight();
}
