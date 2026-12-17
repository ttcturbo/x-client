package com.xclienthud.replay;

import com.xclienthud.Compat;
import com.xclienthud.HudChrome;
import com.xclienthud.ModMenuPrefs;
import com.xclienthud.XClientHudClient;
import net.minecraft.client.Minecraft;
import net.minecraft.client.gui.GuiGraphicsExtractor;
import net.minecraft.client.gui.screens.Screen;
import net.minecraft.client.multiplayer.ClientPacketListener;
import net.minecraft.client.player.RemotePlayer;
import net.minecraft.core.BlockPos;
import net.minecraft.core.Holder;
import net.minecraft.network.PacketListener;
import net.minecraft.network.protocol.Packet;
import net.minecraft.sounds.SoundEvent;
import net.minecraft.sounds.SoundSource;
import net.minecraft.world.InteractionHand;
import net.minecraft.world.entity.Entity;
import net.minecraft.world.entity.LivingEntity;
import net.minecraft.world.item.component.SwingAnimation;

/** The rest of the mod talks to replays through here. Nothing in it may throw into the game. */
public final class Replay {
   private static String message = "";
   private static long messageUntil;
   private static boolean broken;

   private Replay() {
   }

   public static boolean available() {
      return true;
   }

   public static void init() {
      Thread t = new Thread(() -> {
         try {
            ReplayFile.recover();
         } catch (Throwable e) {
            XClientHudClient.LOGGER.warn("Replay recovery failed", e);
         }
      }, "X Client replay recovery");
      t.setDaemon(true);
      t.start();
   }

   // ------------------------------------------------------------- menu

   public static boolean watching() {
      return ReplayPlayer.watching();
   }

   public static boolean recording() {
      return ReplayRecorder.active();
   }

   public static boolean recordingPaused() {
      return ReplayRecorder.paused();
   }

   public static String recordingTime() {
      return time(ReplayRecorder.ticks());
   }

   public static String record() {
      String error = ReplayRecorder.start(Minecraft.getInstance());
      return error != null ? error : "Recording. Open this menu to pause or stop.";
   }

   public static String togglePause() {
      ReplayRecorder.setPaused(!ReplayRecorder.paused());
      return ReplayRecorder.paused() ? "Recording paused." : "Recording again.";
   }

   public static String stop() {
      return ReplayRecorder.stop() ? "Replay saved." : "Too short to save.";
   }

   /** The replay buffer is on: the last moments can be saved at any time. */
   public static boolean buffering() {
      return ReplayRecorder.buffering();
   }

   public static String bufferLength() {
      int s = ReplaySettings.bufferSeconds();
      return s < 60 ? s + "s" : s / 60 + "m";
   }

   public static String saveBuffer() {
      return ReplayRecorder.saveBuffer();
   }

   public static Screen listScreen(Screen parent) {
      return new ReplayListScreen(parent);
   }

   public static Screen settingsScreen(Screen parent) {
      return new ReplaySettingsScreen(parent);
   }

   /** The Replay module in the menu. */
   static boolean enabled() {
      return ModMenuPrefs.on("replay");
   }

   /** The menu key belongs to the replay controls while one plays (ReplayPlayer reads it itself, paused or not). */
   public static boolean openControls(Minecraft mc) {
      return watching();
   }

   private static boolean recordWasDown;
   private static boolean saveWasDown;

   /** The optional start / stop key and the key that saves the buffer. */
   private static void keys(Minecraft mc) {
      boolean playing = enabled() && mc.level != null && mc.gui.screen() == null;
      boolean record = playing && down(mc, ReplaySettings.recordKey());
      boolean save = playing && ReplaySettings.buffer() && down(mc, ReplaySettings.bufferKey());
      if (record && !recordWasDown) {
         say(recording() ? stop() : ReplayRecorder.start(mc) instanceof String error ? error : "Recording a replay.");
      }
      if (save && !saveWasDown) {
         say(ReplayRecorder.saveBuffer());
      }
      recordWasDown = record;
      saveWasDown = save;
   }

   private static boolean down(Minecraft mc, int key) {
      return key != 0 && Compat.isKeyDown(mc, key);
   }

   static String time(int ticks) {
      int s = ticks / 20;
      return s >= 3600 ? String.format("%d:%02d:%02d", s / 3600, s / 60 % 60, s % 60) : String.format("%d:%02d", s / 60, s % 60);
   }

   static void say(String text) {
      message = text;
      messageUntil = System.currentTimeMillis() + 4000L;
   }

   /** Recording badge and playback bar. True = skip the player's own HUD this frame. */
   public static boolean drawHud(GuiGraphicsExtractor g, Minecraft mc) {
      if (System.currentTimeMillis() < messageUntil) {
         int w = ReplayUi.width(mc, message) + 20;
         HudChrome.smoothBox(g, (g.guiWidth() - w) / 2, 12, w, 22, 8.0F, 0.5F, 0xE6101014, 0x22FFFFFF);
         ReplayUi.text(g, mc, message, (g.guiWidth() - w) / 2 + 10, 19, ReplayUi.TEXT);
      }
      if (watching()) {
         if (!(mc.gui.screen() instanceof ReplayControlsScreen)) {
            ReplayUi.bar(g, mc, -1, -1, null, -1);
         }
         return ReplaySettings.hideHud();
      }
      if (recording() && System.currentTimeMillis() >= messageUntil) {
         ReplayUi.badge(g, mc);
      }
      return false;
   }

   // ------------------------------------------------------------- hooks

   private static void guard(Runnable r) {
      if (broken) {
         return;
      }
      try {
         r.run();
      } catch (Throwable t) {
         XClientHudClient.LOGGER.error("Replay recording failed and is off until you restart", t);
         broken = true;
         try {
            ReplayRecorder.stop();
            ReplayRecorder.dropBuffer();
         } catch (Throwable ignored) {
            // nothing more to save
         }
         say("Recording stopped because of an error. What was recorded is saved.");
      }
   }

   public static void beforePacket(PacketListener listener, Packet<?> packet) {
      if (listener instanceof ClientPacketListener game) {
         ReplayRecorder.handling++;
         guard(() -> ReplayRecorder.onPacket(packet, game));
      }
   }

   public static void afterPacket(PacketListener listener) {
      if (listener instanceof ClientPacketListener) {
         ReplayRecorder.handling = 0;
      }
   }

   public static void frame(Minecraft mc) {
      // A packet that threw never reached afterPacket.
      ReplayRecorder.handling = 0;
      ReplayPlayer.frame(mc);
   }

   public static void beforeRender(Minecraft mc) {
      ReplayPlayer.beforeRender(mc);
   }

   public static void tickStart(Minecraft mc) {
      ReplayPlayer.tickStart(mc);
   }

   public static void tickEnd(Minecraft mc) {
      if (!watching()) {
         guard(() -> {
            ReplayRecorder.tick(mc);
            keys(mc);
         });
      }
   }

   public static float tickMillis() {
      return ReplayPlayer.tickMillis();
   }

   public static void placeSelf(RemotePlayer p) {
      ReplayPlayer.placeSelf(p);
   }

   public static boolean blockScreen(Screen screen) {
      return ReplayPlayer.blockScreen(screen);
   }

   public static void closeGame() {
      guard(ReplayRecorder::close);
   }

   public static void onSwing(LivingEntity who, InteractionHand hand, SwingAnimation animation) {
      if (recording() || buffering()) {
         guard(() -> ReplayRecorder.onSwing(who, hand, animation));
      }
   }

   public static void onSound(Entity source, double x, double y, double z, Holder<SoundEvent> sound, SoundSource category, float volume, float pitch, long seed) {
      if (recording() || buffering()) {
         guard(() -> ReplayRecorder.onSound(source, x, y, z, sound, category, volume, pitch, seed));
      }
   }

   public static void onLevelEvent(Entity source, int type, BlockPos pos, int data) {
      if (recording() || buffering()) {
         guard(() -> ReplayRecorder.onLevelEvent(source, type, pos, data));
      }
   }

   public static void onBreaking(int who, BlockPos pos, int progress) {
      if (recording() || buffering()) {
         guard(() -> ReplayRecorder.onBreaking(who, pos, progress));
      }
   }
}
