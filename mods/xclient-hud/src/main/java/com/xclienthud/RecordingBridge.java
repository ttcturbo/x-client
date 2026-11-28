package com.xclienthud;

import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.nio.file.Path;

public final class RecordingBridge {
   private static final long POLL_MS = 350L;
   private static long lastPollAt;
   private static boolean recording;
   private static long lastCommandTs;

   private RecordingBridge() {
   }

   public static void tick() {
      long now = System.currentTimeMillis();
      if (now - lastPollAt >= 350L) {
         lastPollAt = now;
         reloadState();
      }
   }

   public static boolean isRecording() {
      return recording;
   }

   public static void toggle() {
      writeCommand(recording ? "stop" : "start");
      recording = !recording;
   }

   public static void writeCommand(String action) {
      try {
         Path dir = ModMenuPrefs.xclientDir();
         Files.createDirectories(dir);
         long ts = System.currentTimeMillis();
         if (ts <= lastCommandTs) {
            ts = lastCommandTs + 1L;
         }

         lastCommandTs = ts;
         String json = "{\"action\":\"" + action + "\",\"ts\":" + ts + ",\"source\":\"mod-menu\"}\n";
         Files.writeString(dir.resolve("recording-command.json"), json, StandardCharsets.UTF_8);
      } catch (Exception var5) {
      }
   }

   private static void reloadState() {
      try {
         Path file = ModMenuPrefs.xclientDir().resolve("recording-state.json");
         if (!Files.isRegularFile(file)) {
            return;
         }

         String raw = Files.readString(file, StandardCharsets.UTF_8);
         recording = raw.contains("\"recording\"") && raw.matches("(?s).*\"recording\"\\s*:\\s*true.*");
      } catch (Exception var2) {
      }
   }
}
