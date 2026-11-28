package com.xclienthud;

import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.nio.file.Path;
import java.nio.file.StandardOpenOption;
import java.time.LocalTime;
import java.time.format.DateTimeFormatter;
import java.util.Arrays;

/**
 * Frame pacing diagnostics: every 10 s, while in a world, appends one line to
 * %APPDATA%/.xclient/logs/frame-times.log with average FPS, 1% low, the worst frame and how many frames were
 * hitches (> 50 ms). Cheap: one nanoTime per frame into a fixed array; the file write happens off-thread.
 */
public final class FrameStats {
   private static final int CAP = 8192;
   private static final long WINDOW_NS = 10_000_000_000L;
   private static final float[] frameMs = new float[CAP];
   private static int count;
   private static long last;
   private static long windowStart;

   private FrameStats() {
   }

   // ---- Freeze detector: a watcher thread samples the render thread's stack while a frame is stuck. ----
   private static final long STALL_NS = 120_000_000L;
   private static final int MAX_REPORTS = 150;
   private static volatile long lastFrameNs;
   private static volatile Thread renderThread;
   private static int reports;

   private static void startWatcher() {
      Thread w = new Thread(FrameStats::watch, "xclient-freeze-watch");
      w.setDaemon(true);
      w.setPriority(Thread.MAX_PRIORITY);
      w.start();
   }

   private static void watch() {
      java.util.Map<String, Integer> counts = new java.util.LinkedHashMap<>();
      java.util.Map<String, StackTraceElement[]> traces = new java.util.HashMap<>();
      long stallStart = 0L;
      String screen = "";
      while (reports < MAX_REPORTS) {
         try {
            Thread.sleep(20L);
         } catch (InterruptedException e) {
            return;
         }
         long last = lastFrameNs;
         long gap = System.nanoTime() - last;
         // Over 4 s is a loading screen or a minimized window, not a freeze worth sampling.
         boolean stuck = gap > STALL_NS && gap < 4_000_000_000L && last != 0L && focused();
         if (gap >= 4_000_000_000L) {
            counts.clear();
            traces.clear();
            stallStart = 0L;
            continue;
         }
         if (stuck) {
            if (stallStart == 0L) {
               stallStart = last;
               screen = screenName();
            }
            Thread rt = renderThread;
            if (rt != null) {
               StackTraceElement[] st = rt.getStackTrace();
               String key = topFrames(st, 6);
               counts.merge(key, 1, Integer::sum);
               traces.putIfAbsent(key, st);
            }
         } else if (stallStart != 0L) {
            long ms = (last - stallStart) / 1_000_000L;
            if (ms > STALL_NS / 1_000_000L && ms < 15_000L && !counts.isEmpty()) {
               reports++;
               writeStall(ms, screen, counts, traces);
            }
            counts.clear();
            traces.clear();
            stallStart = 0L;
         }
      }
   }

   private static boolean focused() {
      try {
         return net.minecraft.client.Minecraft.getInstance().isWindowActive();
      } catch (Throwable t) {
         return true;
      }
   }

   private static String screenName() {
      try {
         Object s = net.minecraft.client.Minecraft.getInstance().gui.screen();
         return s == null ? "in game" : s.getClass().getName();
      } catch (Throwable t) {
         return "?";
      }
   }

   private static String topFrames(StackTraceElement[] st, int n) {
      StringBuilder b = new StringBuilder();
      for (int i = 0; i < Math.min(n, st.length); i++) {
         b.append(st[i]).append('\n');
      }
      return b.toString();
   }

   private static void writeStall(long ms, String screen, java.util.Map<String, Integer> counts, java.util.Map<String, StackTraceElement[]> traces) {
      StringBuilder b = new StringBuilder();
      b.append(String.format("[%s] freeze %d ms · screen: %s%n",
         LocalTime.now().format(DateTimeFormatter.ofPattern("HH:mm:ss")), ms, screen));
      counts.entrySet().stream().sorted((x, y) -> y.getValue() - x.getValue()).limit(3).forEach(e -> {
         b.append("  ").append(e.getValue()).append(" samples:\n");
         StackTraceElement[] st = traces.get(e.getKey());
         for (int i = 0; i < Math.min(40, st.length); i++) {
            b.append("    at ").append(st[i]).append('\n');
         }
      });
      try {
         Path file = ModMenuPrefs.xclientDir().resolve("logs").resolve("stalls.log");
         Files.createDirectories(file.getParent());
         Files.writeString(file, b.toString(), StandardCharsets.UTF_8, StandardOpenOption.CREATE, StandardOpenOption.APPEND);
      } catch (Exception ignored) {
      }
   }

   /** Any rendered frame (menus included): only feeds the freeze detector. */
   public static void heartbeat() {
      lastFrameNs = System.nanoTime();
      if (renderThread == null) {
         renderThread = Thread.currentThread();
         startWatcher();
      }
   }

   /** Call once per rendered in-world frame. */
   public static void frame() {
      heartbeat();
      long now = lastFrameNs;
      if (last != 0L) {
         float ms = (now - last) / 1_000_000f;
         // Ignore pauses (alt-tab, loading screens): they are not frame pacing.
         if (ms < 2000f && count < CAP) {
            frameMs[count++] = ms;
         }
      } else {
         windowStart = now;
      }
      last = now;
      if (now - windowStart >= WINDOW_NS && count > 0) {
         flush(now);
      }
   }

   private static void flush(long now) {
      float[] window = Arrays.copyOf(frameMs, count);
      double seconds = (now - windowStart) / 1e9;
      count = 0;
      windowStart = now;
      Thread t = new Thread(() -> write(window, seconds), "xclient-frame-stats");
      t.setDaemon(true);
      t.start();
   }

   private static void write(float[] ms, double seconds) {
      try {
         float[] sorted = ms.clone();
         Arrays.sort(sorted);
         double total = 0;
         int hitches = 0;
         for (float f : ms) {
            total += f;
            if (f > 50f) {
               hitches++;
            }
         }
         double avgFps = ms.length / (total / 1000.0);
         // 1% low: FPS of the slowest 1% of frames (average of their frame times).
         int n1 = Math.max(1, ms.length / 100);
         double slow = 0;
         for (int i = sorted.length - n1; i < sorted.length; i++) {
            slow += sorted[i];
         }
         double low1 = 1000.0 / (slow / n1);
         float p99 = sorted[Math.min(sorted.length - 1, (int) (sorted.length * 0.99))];
         float worst = sorted[sorted.length - 1];
         String line = String.format(
            "[%s] fps avg %.0f · 1%% low %.0f · p99 %.1f ms · worst %.0f ms · hitches>50ms %d · frames %d / %.1fs%n",
            LocalTime.now().format(DateTimeFormatter.ofPattern("HH:mm:ss")), avgFps, low1, p99, worst, hitches, ms.length, seconds
         );
         Path file = ModMenuPrefs.xclientDir().resolve("logs").resolve("frame-times.log");
         Files.createDirectories(file.getParent());
         Files.writeString(file, line, StandardCharsets.UTF_8, StandardOpenOption.CREATE, StandardOpenOption.APPEND);
      } catch (Exception ignored) {
      }
   }
}
