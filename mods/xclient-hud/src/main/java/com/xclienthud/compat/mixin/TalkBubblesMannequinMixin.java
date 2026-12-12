package com.xclienthud.compat.mixin;

import java.util.List;
import net.minecraft.client.entity.ClientMannequin;
import net.talkbubbles.accessor.AbstractClientPlayerEntityAccessor;
import org.spongepowered.asm.mixin.Mixin;

/**
 * Talk Bubbles 1.1.0 crash fix. Its AvatarRenderer hook casts every player-shaped entity to its
 * player chat accessor, but only real players get it, so a mannequin (server NPCs, "SubSMP Bot")
 * coming into view crashed the game with a ClassCastException. Mannequins never chat: give them
 * the accessor with no chat (age 0), which makes Talk Bubbles skip them.
 */
@Mixin(ClientMannequin.class)
public abstract class TalkBubblesMannequinMixin implements AbstractClientPlayerEntityAccessor {
    @Override
    public void talkBubbles$setChatText(List<String> text, int currentAge, int width, int height) {
    }

    @Override
    public List<String> talkBubbles$getChatText() {
        return null;
    }

    @Override
    public int talkBubbles$getOldAge() {
        return 0;
    }

    @Override
    public int talkBubbles$getWidth() {
        return 0;
    }

    @Override
    public int talkBubbles$getHeight() {
        return 0;
    }
}
