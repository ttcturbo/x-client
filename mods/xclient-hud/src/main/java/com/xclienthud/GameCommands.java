package com.xclienthud;

import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.function.Consumer;
import net.minecraft.client.Minecraft;
import net.minecraft.client.multiplayer.ServerData;
import net.minecraft.network.chat.Component;

/**
 * Asks the X Client launcher to do things only it can, like restarting the whole game.
 * Commands go through %APPDATA%/.xclient/game-command.json and the launcher answers in
 * game-command-ack.json, so we never quit unless the launcher is there to start us again.
 */
public final class GameCommands {
   private static final long ACK_WAIT_MS = 3000L;
   private static volatile boolean pending;

   private GameCommands() {
   }

   public static boolean isPending() {
      return pending;
   }

   /** Server to rejoin after a restart, or null in singleplayer / the menus. */
   public static String currentServer(Minecraft mc) {
      if (mc.isLocalServer()) {
         return null;
      }

      ServerData server = mc.getCurrentServer();
      return server != null && server.ip != null && !server.ip.isBlank() ? server.ip : null;
   }

   /**
    * Restart Minecraft: the launcher waits for this game to close and launches it again with
    * the same profile and account. {@code status} gets a message to show if it can't happen.
    */
   public static void requestRestart(Minecraft mc, boolean rejoin, Consumer<String> status) {
      if (pending) {
         return;
      }

      String server = rejoin ? currentServer(mc) : null;
      long ts = System.currentTimeMillis();
      pending = true;
      try {
         Path dir = ModMenuPrefs.xclientDir();
         Files.createDirectories(dir);
         Files.deleteIfExists(dir.resolve("game-command-ack.json"));
         String json = "{\"action\":\"restart\",\"ts\":" + ts + ",\"pid\":" + ProcessHandle.current().pid()
            + (server != null ? ",\"rejoin\":\"" + escape(server) + "\"" : "") + "}\n";
         Files.writeString(dir.resolve("game-command.json"), json, StandardCharsets.UTF_8);
      } catch (Exception e) {
         pending = false;
         status.accept("Couldn't reach X Client: " + e.getMessage());
         return;
      }

      Thread waiter = new Thread(() -> {
         String ack = waitForAck(ts);
         mc.execute(() -> {
            if (ack == null) {
               pending = false;
               status.accept("X Client launcher isn't open. Start the game from X Client to restart it.");
            } else if (ack.contains("\"busy\":true")) {
               pending = false;
               status.accept("A restart is already in progress.");
            } else {
               // Leave the world properly first so singleplayer saves, then quit; the launcher relaunches.
               if (mc.level != null) {
                  mc.disconnectFromWorld(Component.literal("Restarting Minecraft..."));
               }

               mc.stop();
            }
         });
      }, "XClient restart");
      waiter.setDaemon(true);
      waiter.start();
   }

   private static String waitForAck(long ts) {
      Path file = ModMenuPrefs.xclientDir().resolve("game-command-ack.json");
      long until = System.currentTimeMillis() + ACK_WAIT_MS;
      while (System.currentTimeMillis() < until) {
         try {
            if (Files.isRegularFile(file)) {
               String raw = Files.readString(file, StandardCharsets.UTF_8);
               if (raw.matches("(?s).*\"ts\"\\s*:\\s*" + ts + "\\b.*")) {
                  return raw;
               }
            }
            Thread.sleep(150L);
         } catch (InterruptedException e) {
            return null;
         } catch (Exception ignored) {
         }
      }

      return null;
   }

   private static String escape(String s) {
      return s.replace("\\", "\\\\").replace("\"", "\\\"");
   }
}
