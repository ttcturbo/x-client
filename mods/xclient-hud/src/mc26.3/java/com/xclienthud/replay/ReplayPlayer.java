package com.xclienthud.replay;

import com.mojang.authlib.GameProfile;
import com.mojang.blaze3d.platform.InputConstants;
import com.xclienthud.Compat;
import com.xclienthud.MenuKeyCodes;
import com.xclienthud.ModMenuPrefs;
import com.xclienthud.XClientHudClient;
import io.netty.buffer.ByteBuf;
import io.netty.channel.ChannelFutureListener;
import java.nio.charset.StandardCharsets;
import java.util.ArrayList;
import java.util.Comparator;
import java.util.HashMap;
import java.util.HashSet;
import java.util.List;
import java.util.Map;
import java.util.Optional;
import java.util.Set;
import java.util.UUID;
import net.minecraft.client.CameraType;
import net.minecraft.client.Minecraft;
import net.minecraft.client.Options;
import net.minecraft.client.gui.screens.ChatScreen;
import net.minecraft.client.gui.screens.DeathScreen;
import net.minecraft.client.gui.screens.GenericMessageScreen;
import net.minecraft.client.gui.screens.LevelLoadingScreen;
import net.minecraft.client.gui.screens.PauseScreen;
import net.minecraft.client.gui.screens.Screen;
import net.minecraft.client.gui.screens.TitleScreen;
import net.minecraft.client.gui.screens.inventory.AbstractContainerScreen;
import net.minecraft.client.multiplayer.ClientPacketListener;
import net.minecraft.client.multiplayer.ClientRegistryLayer;
import net.minecraft.client.multiplayer.CommonListenerCookie;
import net.minecraft.client.multiplayer.LevelLoadTracker;
import net.minecraft.client.multiplayer.RegistryDataCollector;
import net.minecraft.client.player.AbstractClientPlayer;
import net.minecraft.client.player.LocalPlayer;
import net.minecraft.client.player.RemotePlayer;
import net.minecraft.client.telemetry.TelemetryEventSender;
import net.minecraft.client.telemetry.WorldSessionTelemetryManager;
import net.minecraft.core.RegistryAccess;
import net.minecraft.network.Connection;
import net.minecraft.network.DisconnectionDetails;
import net.minecraft.network.FriendlyByteBuf;
import net.minecraft.network.RegistryFriendlyByteBuf;
import net.minecraft.network.chat.Component;
import net.minecraft.network.codec.StreamCodec;
import net.minecraft.network.protocol.Packet;
import net.minecraft.network.protocol.PacketFlow;
import net.minecraft.network.protocol.common.ClientboundUpdateTagsPacket;
import net.minecraft.network.protocol.configuration.ClientboundRegistryDataPacket;
import net.minecraft.network.protocol.game.ClientGamePacketListener;
import net.minecraft.network.protocol.game.ClientboundLoginPacket;
import net.minecraft.network.protocol.game.ClientboundPlayerInfoUpdatePacket;
import net.minecraft.network.protocol.game.ClientboundRespawnPacket;
import net.minecraft.network.protocol.game.ClientboundSystemChatPacket;
import net.minecraft.network.protocol.game.CommonPlayerSpawnInfo;
import net.minecraft.network.protocol.game.GameProtocols;
import net.minecraft.resources.Identifier;
import net.minecraft.server.ServerLinks;
import net.minecraft.util.Mth;
import net.minecraft.world.entity.Entity;
import net.minecraft.world.flag.FeatureFlagSet;
import net.minecraft.world.flag.FeatureFlags;
import net.minecraft.world.level.ClipContext;
import net.minecraft.world.level.GameType;
import net.minecraft.world.phys.HitResult;
import net.minecraft.world.phys.Vec3;

/**
 * Plays a replay: feeds the recorded packets to a normal game connection that isn't connected to anything. You are a
 * spectator with a made-up id; the recorded player is an ordinary other player. Main thread only.
 */
final class ReplayPlayer {
   /** Long enough that no tick ever comes: the world stands still while frames keep drawing. */
   private static final float FROZEN = 1.0E12F;
   private static final int CAMERA_ID = -777_000;
   private static final GameProfile CAMERA = new GameProfile(UUID.fromString("7c1e0000-0000-4000-8000-00000000cafe"), "Camera");
   static final double[] SPEEDS = {0.1, 0.25, 0.5, 1.0, 2.0, 4.0, 8.0};
   static final int FIRST = 0;
   static final int THIRD = 1;
   static final int FREE = 2;

   private static ReplayFile.Info info;
   private static ReplayFile.Info opening;
   private static boolean leaving;
   private static Screen parent;
   private static ReplayFile.Reader reader;
   private static ReplayFile.Record next;
   private static RegistryAccess.Frozen registries;
   private static FeatureFlagSet features;
   private static StreamCodec<ByteBuf, Packet<? super ClientGamePacketListener>> codec;
   private static ClientPacketListener listener;
   private static CameraType oldCamera;

   private static int tick;
   private static boolean ended;
   private static boolean paused;
   private static int speed = 3;
   /** Where a jump is heading, or -1. The world loads over several frames so the game never looks hung. */
   private static int seekTo = -1;
   private static int seekFrom;
   /** A jump asked for while one is running (or from a click, where changing worlds isn't safe). */
   private static int wantSeek = -1;
   /** Ticks left to let moved things settle and light update after a jump. */
   private static int settle;
   private static boolean shown;
   private static boolean busy;

   private static int view;
   private static int target;
   private static ReplayRecorder.SelfState self;
   private static Vec3 camera = Vec3.ZERO;
   private static Vec3 velocity = Vec3.ZERO;
   private static long lastFrame;
   static boolean barHidden;
   private static final Map<Integer, Boolean> KEYS = new HashMap<>();
   private static final Set<Class<?>> WARNED = new HashSet<>();

   private ReplayPlayer() {
   }

   static boolean watching() {
      return info != null;
   }

   static boolean seeking() {
      return seekTo >= 0 || wantSeek >= 0;
   }

   static float seekProgress() {
      return seekTo <= seekFrom ? 0.0F : Mth.clamp((tick - seekFrom) / (float)(seekTo - seekFrom), 0.0F, 1.0F);
   }

   static ReplayFile.Info info() {
      return info;
   }

   static int tick() {
      return wantSeek >= 0 ? wantSeek : seekTo >= 0 ? seekTo : tick;
   }

   static boolean paused() {
      return paused || ended;
   }

   static double speed() {
      return SPEEDS[speed];
   }

   static int view() {
      return view;
   }

   static String targetName() {
      Minecraft mc = Minecraft.getInstance();
      Entity e = mc.level == null ? null : mc.level.getEntity(target);
      return e == null ? "" : e.getName().getString();
   }

   // ------------------------------------------------------------- controls

   /** Starts on the next frame: worlds can't be swapped from inside a click. */
   static void open(ReplayFile.Info replay, Screen from) {
      opening = replay;
      parent = from;
   }

   static void exit() {
      leaving = true;
   }

   static void togglePause() {
      if (ended) {
         seek(0);
         paused = false;
      } else {
         paused = !paused;
      }
   }

   static void changeSpeed(int by) {
      speed = Mth.clamp(speed + by, 0, SPEEDS.length - 1);
   }

   static void cycleSpeed() {
      speed = (speed + 1) % SPEEDS.length;
   }

   static void seek(int to) {
      if (info != null) {
         wantSeek = Mth.clamp(to, 0, Math.max(0, info.ticks() - 1));
      }
   }

   static void skip(int seconds) {
      seek(tick() + seconds * 20);
   }

   static void nextView() {
      view = (view + 1) % 3;
      velocity = Vec3.ZERO;
   }

   /** The next player nearby; after the last one, back to whoever recorded. */
   static void nextPlayer() {
      Minecraft mc = Minecraft.getInstance();
      if (mc.level == null) {
         return;
      }
      List<AbstractClientPlayer> players = new ArrayList<>(mc.level.players());
      players.removeIf(p -> p == mc.player);
      players.sort(Comparator.comparing((AbstractClientPlayer p) -> p.getId() != info.selfId()).thenComparingInt(Entity::getId));
      if (players.isEmpty()) {
         return;
      }
      int at = 0;
      for (int i = 0; i < players.size(); i++) {
         if (players.get(i).getId() == target) {
            at = i + 1;
         }
      }
      target = players.get(at % players.size()).getId();
      if (view == FREE) {
         view = THIRD;
      }
   }

   // ------------------------------------------------------------- opening and leaving

   private static void begin(Minecraft mc) {
      ReplayFile.Info replay = opening;
      opening = null;
      try (ReplayFile.Reader r = new ReplayFile.Reader(replay.path())) {
         RegistryDataCollector collector = new RegistryDataCollector();
         FeatureFlagSet flags = FeatureFlags.DEFAULT_FLAGS;
         for (ReplayFile.Record rec; (rec = r.next()) != null && rec.kind() != ReplayFile.PACKET; ) {
            switch (rec.kind()) {
               case ReplayFile.FEATURES -> flags = FeatureFlags.REGISTRY.fromNames(
                  new String(rec.data(), StandardCharsets.UTF_8).lines().filter(s -> !s.isBlank()).map(Identifier::parse).toList(), unknown -> {
                  });
               case ReplayFile.REGISTRY -> {
                  ClientboundRegistryDataPacket p = ClientboundRegistryDataPacket.STREAM_CODEC.decode(new FriendlyByteBuf(ReplayFile.buf(rec.data())));
                  collector.appendContents(p.registry(), p.entries());
               }
               case ReplayFile.TAGS -> collector.appendTags(ClientboundUpdateTagsPacket.STREAM_CODEC.decode(new FriendlyByteBuf(ReplayFile.buf(rec.data()))).tags());
               default -> {
               }
            }
         }
         // Leave the current world first; its registries are shared with the new one's tags.
         if (mc.level != null) {
            mc.level.disconnect(Component.literal("Watching a replay"));
         }
         mc.disconnect(new GenericMessageScreen(Component.literal("Loading replay...")), false);
         registries = collector.collectGameRegistries(mc.getResourceManager(), ClientRegistryLayer.createRegistryAccess().compositeAccess(), false);
         features = flags;
         codec = GameProtocols.CLIENTBOUND_TEMPLATE.bind(RegistryFriendlyByteBuf.decorator(registries)).codec();
         info = replay;
         if (oldCamera == null) {
            oldCamera = mc.options.getCameraType();
         }
         view = ReplaySettings.startView();
         target = replay.selfId();
         self = null;
         speed = ReplaySettings.startSpeed();
         paused = false;
         shown = false;
         barHidden = !ReplaySettings.showBar();
         KEYS.clear();
         WARNED.clear();
         restart(mc);
         seekTo = 0;
      } catch (Exception e) {
         XClientHudClient.LOGGER.error("Could not play {}", replay.path(), e);
         close();
         Screen back = parent != null ? parent : new TitleScreen();
         if (mc.level != null || mc.getConnection() != null) {
            mc.disconnect(back, false);
         } else {
            mc.gui.setScreen(back);
         }
         Replay.say("That replay couldn't be played. See the game log.");
      }
   }

   /** Back to the very start: an empty world and a fresh connection. */
   private static void restart(Minecraft mc) throws Exception {
      if (reader != null) {
         reader.close();
      }
      if (mc.level != null) {
         mc.clearClientLevel(new GenericMessageScreen(Component.literal("Going back...")));
      }
      reader = new ReplayFile.Reader(info.path());
      do {
         next = reader.next();
      } while (next != null && next.kind() != ReplayFile.PACKET);
      tick = 0;
      ended = false;
      ReplayConnection connection = new ReplayConnection();
      listener = new ClientPacketListener(mc, connection, new CommonListenerCookie(new LevelLoadTracker(), CAMERA,
         new WorldSessionTelemetryManager(TelemetryEventSender.DISABLED, false, null, null, UUID.randomUUID()), registries, features, "replay", null, parent,
         new HashMap<>(), null, new HashMap<>(), ServerLinks.EMPTY, new HashMap<>(), true));
      connection.game = listener;
   }

   private static void leave(Minecraft mc) {
      leaving = false;
      Screen back = new ReplayListScreen(new TitleScreen());
      close();
      mc.disconnect(back, false);
   }

   private static void close() {
      if (oldCamera != null) {
         Minecraft.getInstance().options.setCameraType(oldCamera);
         oldCamera = null;
      }
      if (reader != null) {
         try {
            reader.close();
         } catch (Exception e) {
            XClientHudClient.LOGGER.debug("Closing replay: {}", e.toString());
         }
      }
      info = null;
      reader = null;
      next = null;
      listener = null;
      registries = null;
      codec = null;
      self = null;
      seekTo = -1;
      wantSeek = -1;
      settle = 0;
   }

   // ------------------------------------------------------------- playing

   /** Every frame, before ticks. */
   static void frame(Minecraft mc) {
      if (busy) {
         return;
      }
      busy = true;
      try {
         if (opening != null) {
            begin(mc);
         }
         if (info == null) {
            leaving = false;
            return;
         }
         if (leaving) {
            leave(mc);
            return;
         }
         if (shown && (mc.player == null || mc.getConnection() != listener)) {
            // Something else closed the world.
            close();
            return;
         }
         keys(mc);
         if (wantSeek >= 0 && shown) {
            int to = wantSeek;
            wantSeek = -1;
            if (to < tick || ended) {
               restart(mc);
            }
            seekFrom = tick;
            seekTo = to;
         }
         if (seekTo >= 0) {
            long until = System.nanoTime() + 45_000_000L;
            while (next != null && next.tick() <= seekTo && System.nanoTime() < until) {
               play(mc, true);
            }
            if (next == null || next.tick() > seekTo) {
               arrived(mc);
            }
         }
      } catch (Exception e) {
         XClientHudClient.LOGGER.error("Replay stopped", e);
         leave(mc);
         Replay.say("The replay stopped: part of it can't be read.");
      } finally {
         busy = false;
      }
   }

   private static void arrived(Minecraft mc) {
      tick = seekTo;
      seekTo = -1;
      settle = 10;
      Entity e = mc.level == null || self == null ? null : mc.level.getEntity(self.id());
      if (e != null) {
         e.setPos(self.x(), self.y(), self.z());
         e.setYRot(self.yRot());
         e.setXRot(self.xRot());
         e.setYHeadRot(self.head());
         e.setYBodyRot(self.yRot());
         e.setOldPosAndRot();
      }
      if (!shown) {
         shown = true;
         if (self != null) {
            camera = new Vec3(self.x(), self.y() + 1.62, self.z());
            if (mc.player != null) {
               mc.player.setYRot(self.yRot());
               mc.player.setXRot(self.xRot());
            }
         }
      }
      closeLoading(mc);
   }

   private static void closeLoading(Minecraft mc) {
      Screen s = mc.gui.screen();
      if (s instanceof LevelLoadingScreen || s instanceof GenericMessageScreen) {
         mc.gui.setScreen(null);
      }
   }

   /** Start of a game tick: the next 1/20 second of the recording. */
   static void tickStart(Minecraft mc) {
      if (info == null || !shown || seekTo >= 0 || busy) {
         return;
      }
      closeLoading(mc);
      if (settle > 0) {
         settle--;
         return;
      }
      if (paused || ended) {
         return;
      }
      tick++;
      try {
         while (next != null && next.tick() <= tick) {
            play(mc, false);
         }
      } catch (Exception e) {
         XClientHudClient.LOGGER.error("Replay cut short", e);
         next = null;
      }
      if (next == null) {
         ended = true;
      }
   }

   static float tickMillis() {
      if (!shown || seekTo >= 0) {
         return FROZEN;
      }
      if (settle > 0) {
         return 5.0F;
      }
      return paused || ended ? FROZEN : (float)(50.0 / SPEEDS[speed]);
   }

   private static void play(Minecraft mc, boolean jumping) throws Exception {
      ReplayFile.Record rec = next;
      tick = Math.max(tick, rec.tick());
      if (rec.kind() == ReplayFile.SELF) {
         self = ReplayRecorder.SelfState.read(rec.data());
      } else if (rec.kind() == ReplayFile.PACKET) {
         Packet<? super ClientGamePacketListener> packet = null;
         try {
            packet = codec.decode(ReplayFile.buf(rec.data()));
            if (!(jumping && ReplayPackets.momentary(packet)) && !(packet instanceof ClientboundSystemChatPacket && !ReplaySettings.showChat())) {
               handle(packet);
            }
         } catch (Exception e) {
            // One bad packet (a server bug, usually) shouldn't end the replay.
            if (WARNED.add(packet == null ? ReplayPlayer.class : packet.getClass())) {
               XClientHudClient.LOGGER.warn("Replay skipped a packet: {}", packet == null ? "unreadable" : packet.getClass().getSimpleName(), e);
            }
         }
      }
      next = reader.next();
   }

   private static void handle(Packet<? super ClientGamePacketListener> packet) {
      if (packet instanceof ClientboundLoginPacket p) {
         new ClientboundLoginPacket(CAMERA_ID, false, p.levels(), p.maxPlayers(), p.chunkRadius(), p.simulationDistance(), false, false, false,
            spectator(p.commonPlayerSpawnInfo()), false, false).handle(listener);
         // The game asks the player list who is a spectator, so the camera needs a (hidden) entry.
         ReplayRecorder.playerInfo(List.of(new ClientboundPlayerInfoUpdatePacket.Entry(CAMERA.id(), CAMERA, false, 0, GameType.SPECTATOR, null, true, 0, null)))
            .handle(listener);
      } else if (packet instanceof ClientboundRespawnPacket p) {
         new ClientboundRespawnPacket(spectator(p.commonPlayerSpawnInfo()), p.dataToKeep()).handle(listener);
      } else {
         packet.handle(listener);
      }
   }

   private static CommonPlayerSpawnInfo spectator(CommonPlayerSpawnInfo s) {
      return new CommonPlayerSpawnInfo(s.dimensionType(), s.dimension(), s.seed(), GameType.SPECTATOR, Optional.empty(), s.isDebug(), s.isFlat(),
         Optional.empty(), 0, s.seaLevel());
   }

   /** From the recorded player's own tick, once their last position is stored, so walking and turning look right. */
   static void placeSelf(RemotePlayer p) {
      if (info == null || self == null || p.getId() != self.id()) {
         return;
      }
      if (!p.isPassenger()) {
         p.setPos(self.x(), self.y(), self.z());
      }
      p.setYRot(self.yRot());
      p.setXRot(self.xRot());
      p.setYHeadRot(self.head());
      p.setOnGround(self.ground());
   }

   // ------------------------------------------------------------- camera

   /** Every frame, after ticks. */
   static void beforeRender(Minecraft mc) {
      if (info == null || !shown || mc.player == null || mc.level == null) {
         return;
      }
      long now = System.nanoTime();
      double dt = Math.min(0.1, (now - lastFrame) / 1.0E9);
      lastFrame = now;
      LocalPlayer me = mc.player;
      me.noPhysics = true;
      mc.options.setCameraType(CameraType.FIRST_PERSON);
      float partial = mc.getDeltaTracker().getGameTimeDeltaPartialTick(true);
      Entity who = mc.level.getEntity(target);
      if (who == null && self != null && target == info.selfId()) {
         // A new life or dimension can come with a new id.
         who = mc.level.getEntity(self.id());
      }
      Entity eyes = view == FIRST && who != null ? who : me;
      if (view == FIRST && who != null) {
         camera = who.getEyePosition(partial);
         me.setYRot(who.getViewYRot(partial));
         me.setXRot(who.getViewXRot(partial));
      } else if (view == THIRD && who != null) {
         Vec3 from = who.getEyePosition(partial);
         Vec3 look = Vec3.directionFromRotation(me.getXRot(), me.getYRot());
         Vec3 to = from.subtract(look.scale(4.5));
         HitResult hit = mc.level.clip(new ClipContext(from, to, ClipContext.Block.VISUAL, ClipContext.Fluid.NONE, me));
         camera = hit.getType() == HitResult.Type.MISS ? to : hit.getLocation().add(look.scale(0.25));
      } else {
         fly(mc, me, dt);
      }
      me.setPos(camera.x, camera.y - me.getEyeHeight(), camera.z);
      me.setOldPosAndRot();
      if (mc.getCameraEntity() != eyes) {
         mc.setCameraEntity(eyes);
      }
   }

   private static void fly(Minecraft mc, LocalPlayer me, double dt) {
      Vec3 want = Vec3.ZERO;
      if (mc.gui.screen() == null) {
         Options o = mc.options;
         double forward = (o.keyUp.isDown() ? 1 : 0) - (o.keyDown.isDown() ? 1 : 0);
         double left = (o.keyLeft.isDown() ? 1 : 0) - (o.keyRight.isDown() ? 1 : 0);
         double up = (o.keyJump.isDown() ? 1 : 0) - (o.keyShift.isDown() ? 1 : 0);
         double yaw = Math.toRadians(me.getYRot());
         want = new Vec3(left * Math.cos(yaw) - forward * Math.sin(yaw), 0.0, forward * Math.cos(yaw) + left * Math.sin(yaw));
         if (want.lengthSqr() > 1.0) {
            want = want.normalize();
         }
         want = want.add(0.0, up, 0.0).scale(ReplaySettings.cameraSpeed() * (o.keySprint.isDown() ? 3.0 : 1.0));
      }
      velocity = velocity.lerp(want, 1.0 - Math.exp(-dt * 12.0));
      camera = camera.add(velocity.scale(dt));
   }

   // ------------------------------------------------------------- keys

   private static boolean pressed(Minecraft mc, int key) {
      boolean down;
      try {
         down = Compat.isKeyDown(mc, key);
      } catch (Throwable t) {
         down = false;
      }
      Boolean before = KEYS.put(key, down);
      return down && before != null && !before;
   }

   /** Polled per frame, not per tick: ticks stop while paused. */
   private static void keys(Minecraft mc) {
      boolean p = pressed(mc, InputConstants.KEY_P);
      boolean left = pressed(mc, InputConstants.KEY_LEFT);
      boolean right = pressed(mc, InputConstants.KEY_RIGHT);
      boolean up = pressed(mc, InputConstants.KEY_UP);
      boolean down = pressed(mc, InputConstants.KEY_DOWN);
      boolean c = pressed(mc, InputConstants.KEY_C);
      boolean n = pressed(mc, InputConstants.KEY_N);
      boolean h = pressed(mc, InputConstants.KEY_H);
      boolean menu = pressed(mc, MenuKeyCodes.toGlfw(ModMenuPrefs.menuKeycode()));
      Screen screen = mc.gui.screen();
      boolean controls = screen instanceof ReplayControlsScreen;
      if (!shown || screen != null && !controls) {
         return;
      }
      if (p) {
         togglePause();
      }
      if (left || right) {
         skip(left ? -ReplaySettings.skipSeconds() : ReplaySettings.skipSeconds());
      }
      if (up || down) {
         changeSpeed(up ? 1 : -1);
      }
      if (c) {
         nextView();
      }
      if (n) {
         nextPlayer();
      }
      if (h) {
         barHidden = !barHidden;
      }
      if (menu) {
         mc.gui.setScreen(controls ? null : new ReplayControlsScreen());
      }
   }

   /** Esc shows the controls. Inventory, chat and the rest have nothing to do in a replay. */
   static boolean blockScreen(Screen screen) {
      if (info == null || screen == null) {
         return false;
      }
      if (screen instanceof PauseScreen) {
         Minecraft mc = Minecraft.getInstance();
         if (shown && !(mc.gui.screen() instanceof ReplayControlsScreen)) {
            mc.gui.setScreen(new ReplayControlsScreen());
         }
         return true;
      }
      return screen instanceof AbstractContainerScreen<?> || screen instanceof ChatScreen || screen instanceof DeathScreen;
   }

   /** A connection to nowhere: sends nothing, never drops. */
   private static final class ReplayConnection extends Connection {
      ClientPacketListener game;

      ReplayConnection() {
         super(PacketFlow.CLIENTBOUND);
      }

      @Override
      public void send(Packet<?> packet) {
      }

      @Override
      public void send(Packet<?> packet, ChannelFutureListener after) {
      }

      @Override
      public void send(Packet<?> packet, ChannelFutureListener after, boolean flush) {
      }

      @Override
      public void flushChannel() {
      }

      @Override
      public void tick() {
         if (this.game != null) {
            this.game.tick();
         }
      }

      @Override
      public boolean isConnected() {
         return true;
      }

      @Override
      public void disconnect(Component reason) {
      }

      @Override
      public void disconnect(DisconnectionDetails details) {
      }

      @Override
      public void handleDisconnection() {
      }
   }
}
