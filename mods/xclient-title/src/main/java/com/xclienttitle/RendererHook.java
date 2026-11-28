package com.xclienttitle;

import net.fabricmc.fabric.api.client.rendering.v1.PictureInPictureRendererRegistry;

final class RendererHook {
    private RendererHook() {}

    static void register() {
        PictureInPictureRendererRegistry.register(context -> new XPlayerRenderer());
    }
}
