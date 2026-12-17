package com.xclienthud.replay;

import com.mojang.blaze3d.platform.InputConstants;
import com.xclienthud.ModMenuPrefs;

/** Replay options, kept with the other menu settings in mod-menu.json. */
final class ReplaySettings {
   static final String[] LIMITS = {"Off", "15 min", "30 min", "1 hour", "2 hours"};
   private static final int[] LIMIT_MINUTES = {0, 15, 30, 60, 120};
   static final String[] CORNERS = {"Off", "Top left", "Top right", "Bottom left", "Bottom right", "Top middle"};
   static final String[] VIEWS = {"First person", "Third person", "Free camera"};
   static final String[] SKIPS = {"5 sec", "10 sec", "30 sec", "60 sec"};
   private static final int[] SKIP_SECONDS = {5, 10, 30, 60};
   static final String[] CAMERA_SPEEDS = {"Slow", "Normal", "Fast", "Very fast"};
   private static final double[] BLOCKS_PER_SECOND = {4.0, 11.0, 25.0, 60.0};

   static final String[] KEYS = {"Off", "F7", "F8", "F9", "F10"};
   private static final int[] KEY_CODES = {0, InputConstants.KEY_F7, InputConstants.KEY_F8, InputConstants.KEY_F9, InputConstants.KEY_F10};
   static final String[] BUFFER_LENGTHS = {"15 sec", "30 sec", "1 min", "2 min"};
   private static final int[] BUFFER_SECONDS = {15, 30, 60, 120};
   static final String[] START_SPEEDS = {"0.25x", "0.5x", "1x", "2x", "4x"};

   private ReplaySettings() {
   }

   static int choice(String key, String[] options, int fallback) {
      String v = ModMenuPrefs.strPref(key, options[fallback]);
      for (int i = 0; i < options.length; i++) {
         if (options[i].equals(v)) {
            return i;
         }
      }
      return fallback;
   }

   static boolean autoRecord() {
      return ModMenuPrefs.opt("replay_auto_record", false);
   }

   /** Key that starts and stops a recording, 0 = none. */
   static int recordKey() {
      return KEY_CODES[choice("replay_key", KEYS, 0)];
   }

   /** Keeps the last moments without recording, to save when something good happens. */
   static boolean buffer() {
      return ModMenuPrefs.opt("replay_buffer", false);
   }

   static int bufferSeconds() {
      return BUFFER_SECONDS[choice("replay_buffer_length", BUFFER_LENGTHS, 1)];
   }

   static int bufferKey() {
      return KEY_CODES[choice("replay_buffer_key", KEYS, 3)];
   }

   static String length(int seconds) {
      if (seconds < 60) {
         return seconds == 1 ? "second" : seconds + " seconds";
      }
      return seconds == 60 ? "minute" : seconds % 60 == 0 ? seconds / 60 + " minutes" : seconds / 60 + " min " + seconds % 60 + " sec";
   }

   /** Index into ReplayPlayer.SPEEDS. */
   static int startSpeed() {
      return 1 + choice("replay_start_speed", START_SPEEDS, 2);
   }

   static boolean showBar() {
      return ModMenuPrefs.opt("replay_bar", true);
   }

   static boolean showChat() {
      return ModMenuPrefs.opt("replay_chat", true);
   }

   static boolean hideHud() {
      return ModMenuPrefs.opt("replay_hide_hud", true);
   }

   static int limitMinutes() {
      return LIMIT_MINUTES[choice("replay_limit", LIMITS, 0)];
   }

   static int badgeCorner() {
      return choice("replay_badge", CORNERS, 5);
   }

   static int startView() {
      return choice("replay_start_view", VIEWS, 0);
   }

   static int skipSeconds() {
      return SKIP_SECONDS[choice("replay_skip", SKIPS, 1)];
   }

   static double cameraSpeed() {
      return BLOCKS_PER_SECOND[choice("replay_camera_speed", CAMERA_SPEEDS, 1)];
   }
}
