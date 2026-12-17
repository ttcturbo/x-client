package com.xclienthud;

import net.fabricmc.api.ClientModInitializer;
import org.slf4j.Logger;
import org.slf4j.LoggerFactory;

public final class XClientHudClient implements ClientModInitializer {
   public static final String MOD_ID = "xclienthud";
   public static final Logger LOGGER = LoggerFactory.getLogger("xclienthud");

   public void onInitializeClient() {
      // Media Player HUD: connects to X Client's video player (same as the launcher's Video HUD).
      MediaBridge.start();
      com.xclientviewmodel.ViewModelConfig.load();
      com.xclienthud.particles.ParticleSettings.load();
      com.xclienthud.replay.Replay.init();
      if (ModMenuController.MENU_KEY != null && HudEditController.EDIT_KEY != null && WaypointController.ADD_KEY != null && ModuleController.ZOOM_KEY != null && ModuleController.FREELOOK_KEY != null && ModuleController.SNAPLOOK_KEY != null) {
         LOGGER.info(
            "X Client HUD loaded. Right Shift opens Mod Menu; B quick-adds waypoints; Adjust opens layout editor; reads %APPDATA%\\.xclient\\mod-menu.json + waypoints.json"
         );
      }
   }
}
