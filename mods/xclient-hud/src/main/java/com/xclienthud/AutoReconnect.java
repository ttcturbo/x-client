package com.xclienthud;

import net.minecraft.client.Minecraft;
import net.minecraft.client.gui.Font;
import net.minecraft.client.gui.GuiGraphicsExtractor;
import net.minecraft.client.gui.screens.ConnectScreen;
import net.minecraft.client.gui.screens.DisconnectedScreen;
import net.minecraft.client.gui.screens.Screen;
import net.minecraft.client.gui.screens.TitleScreen;
import net.minecraft.client.gui.screens.multiplayer.JoinMultiplayerScreen;
import net.minecraft.client.multiplayer.ServerData;
import net.minecraft.client.multiplayer.resolver.ServerAddress;

/**
 * Auto Reconnect: on the Disconnected screen, rejoin the last server after 5 seconds.
 * Leaving the screen cancels it; after 3 failed tries in a row it stops so it never spams a server.
 */
public final class AutoReconnect {
   private static final int DELAY_TICKS = 100;
   private static final int MAX_TRIES = 3;
   private static ServerData lastServer;
   private static Screen countingOn;
   private static int ticksLeft = -1;
   private static int failedTries;
   private static int playedTicks;

   private AutoReconnect() {
   }

   public static void tick(Minecraft mc) {
      if (mc.level != null) {
         ServerData current = mc.getCurrentServer();
         lastServer = current; // null in singleplayer
         if (current != null && ++playedTicks > 600) {
            failedTries = 0; // played 30 s: the last reconnect worked
         }
         ticksLeft = -1;
         countingOn = null;
         return;
      }
      playedTicks = 0;
      Screen screen = mc.gui.screen();
      if (!ModMenuPrefs.on("auto_reconnect") || !(screen instanceof DisconnectedScreen) || lastServer == null || failedTries >= MAX_TRIES) {
         ticksLeft = -1;
         countingOn = null;
         return;
      }
      if (countingOn != screen) {
         countingOn = screen;
         ticksLeft = DELAY_TICKS;
      }
      if (ticksLeft > 0 && --ticksLeft == 0) {
         failedTries++;
         ServerData target = lastServer;
         ConnectScreen.startConnecting(new JoinMultiplayerScreen(new TitleScreen()), mc, ServerAddress.parseString(target.ip), target, false, null);
      }
   }

   /** The countdown line on the Disconnected screen. */
   public static void draw(GuiGraphicsExtractor g, Screen screen) {
      if (screen != countingOn || ticksLeft <= 0) {
         return;
      }
      Minecraft mc = Minecraft.getInstance();
      Font font = mc.font;
      String text = "Reconnecting to " + lastServer.name + " in " + (ticksLeft + 19) / 20 + "s  (try " + (failedTries + 1) + " of " + MAX_TRIES + ")";
      g.centeredText(font, text, g.guiWidth() / 2, 12, 0xFFB8F5C8);
   }
}
