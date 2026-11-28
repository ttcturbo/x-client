package com.xclientvideo;

import net.fabricmc.api.ClientModInitializer;
import net.fabricmc.fabric.api.client.event.lifecycle.v1.ClientTickEvents;
import net.fabricmc.fabric.api.client.rendering.v1.hud.HudElementRegistry;
import net.fabricmc.fabric.api.client.screen.v1.ScreenEvents;
import net.fabricmc.fabric.api.client.screen.v1.ScreenMouseEvents;
import net.minecraft.client.Minecraft;
import net.minecraft.resources.Identifier;

/**
 * X Client Video: the launcher's video player, drawn by Minecraft itself.
 *
 * X Client still runs the player page (YouTube / direct links, controls, end-of-video prompt)
 * off-screen and streams its frames over a local socket; this mod draws them as a texture
 * and sends the mouse and keyboard back while a screen (chat, inventory…) frees the cursor.
 */
public class XClientVideo implements ClientModInitializer {
    public static final String MOD_ID = "xclientvideo";

    @Override
    public void onInitializeClient() {
        VideoBridge.start();
        VideoKeys.register();

        // No screen open: draw as the last HUD layer.
        HudElementRegistry.addLast(Identifier.fromNamespaceAndPath(MOD_ID, "player"), (graphics, tick) -> {
            if (Minecraft.getInstance().screen == null) VideoView.draw(graphics);
        });

        // A screen is open: draw over it, and take the mouse while it is over the player.
        ScreenEvents.AFTER_INIT.register((client, screen, w, h) -> {
            ScreenEvents.afterRender(screen).register((s, graphics, mx, my, delta) -> {
                VideoView.trackMouse();
                VideoView.draw(graphics);
            });
            ScreenMouseEvents.allowMouseClick(screen).register((s, click) -> !VideoView.mouseDown(click.button()));
            ScreenMouseEvents.allowMouseRelease(screen).register((s, click) -> !VideoView.mouseUp(click.button()));
            ScreenMouseEvents.allowMouseDrag(screen).register((s, click, dx, dy) -> !VideoView.isCapturing());
            ScreenMouseEvents.allowMouseScroll(screen).register((s, x, y, h2, v) -> !VideoView.scroll(v));
            ScreenEvents.remove(screen).register(s -> VideoView.screenClosed());
        });

        ClientTickEvents.END_CLIENT_TICK.register(mc -> {
            VideoView.tick(mc);
            VideoKeys.tick(mc);
        });
    }
}
