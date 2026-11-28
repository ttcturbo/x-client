package com.xclienttitle.mixin;

import com.xclienttitle.XTitleScreen;
import net.minecraft.client.Minecraft;
import net.minecraft.client.gui.Gui;
import net.minecraft.client.gui.screens.Screen;
import net.minecraft.client.gui.screens.TitleScreen;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfo;

/** Swaps the vanilla main menu for the X Client one. */
@Mixin(Gui.class)
public abstract class GuiMixin {
    @Inject(method = "setScreen", at = @At("HEAD"), cancellable = true)
    private void xclienttitle$replaceTitle(Screen screen, CallbackInfo ci) {
        // Any screen change while in a world means the next title screen is a fresh arrival.
        boolean inWorld = Minecraft.getInstance().level != null;
        if (inWorld) {
            XTitleScreen.replayIntro();
        }
        // setScreen(null) with no world builds a vanilla TitleScreen inline, so catch that too.
        boolean title = screen == null ? !inWorld : screen.getClass() == TitleScreen.class;
        if (title) {
            ci.cancel();
            ((Gui) (Object) this).setScreen(new XTitleScreen());
        }
    }
}
