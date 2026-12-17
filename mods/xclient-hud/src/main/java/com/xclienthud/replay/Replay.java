package com.xclienthud.replay;

import net.minecraft.client.Minecraft;
import net.minecraft.client.gui.GuiGraphicsExtractor;
import net.minecraft.client.gui.screens.Screen;

/** Replays need Minecraft 26.3; its build replaces this file (src/mc26.3) with the real one. */
public final class Replay {
   private Replay() {
   }

   public static boolean available() {
      return false;
   }

   public static void init() {
   }

   public static boolean watching() {
      return false;
   }

   public static boolean recording() {
      return false;
   }

   public static boolean recordingPaused() {
      return false;
   }

   public static String recordingTime() {
      return "";
   }

   /** Starts recording. Returns what to tell the player. */
   public static String record() {
      return "";
   }

   public static String togglePause() {
      return "";
   }

   public static String stop() {
      return "";
   }

   public static boolean buffering() {
      return false;
   }

   public static String bufferLength() {
      return "";
   }

   public static String saveBuffer() {
      return "";
   }

   public static Screen listScreen(Screen parent) {
      return parent;
   }

   public static Screen settingsScreen(Screen parent) {
      return parent;
   }

   /** Opens the replay controls instead of the mod menu. False when no replay is playing. */
   public static boolean openControls(Minecraft mc) {
      return false;
   }

   /** Recording badge and playback bar. True = skip the player's own HUD this frame. */
   public static boolean drawHud(GuiGraphicsExtractor g, Minecraft mc) {
      return false;
   }
}
