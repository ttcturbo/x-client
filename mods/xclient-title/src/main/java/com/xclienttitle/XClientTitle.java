package com.xclienttitle;

import net.fabricmc.api.ClientModInitializer;
import net.fabricmc.loader.api.FabricLoader;

public final class XClientTitle implements ClientModInitializer {
    /** True once our body+cape renderer is registered (needs Fabric API's rendering module). */
    static boolean capeRenderer;

    @Override
    public void onInitializeClient() {
        if (FabricLoader.getInstance().isModLoaded("fabric-rendering-v1")) {
            // Separate class so Fabric API types are only loaded when it is installed.
            RendererHook.register();
            capeRenderer = true;
        }
    }
}
