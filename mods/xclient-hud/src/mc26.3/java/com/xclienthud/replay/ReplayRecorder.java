package com.xclienthud.replay;

import com.mojang.datafixers.util.Pair;
import com.xclienthud.XClientHudClient;
import com.xclienthud.mixin.BossEventsAccessor;
import com.xclienthud.mixin.EntityDataItemsAccessor;
import com.xclienthud.mixin.LevelMapDataAccessor;
import com.xclienthud.mixin.PlayerInfoEntriesAccessor;
import io.netty.buffer.ByteBuf;
import io.netty.buffer.Unpooled;
import it.unimi.dsi.fastutil.ints.IntArrayList;
import it.unimi.dsi.fastutil.ints.IntList;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.util.ArrayDeque;
import java.util.ArrayList;
import java.util.Comparator;
import java.util.EnumMap;
import java.util.EnumSet;
import java.util.HashMap;
import java.util.List;
import java.util.Map;
import java.util.Optional;
import java.util.Set;
import java.util.stream.Collectors;
import net.minecraft.client.Minecraft;
import net.minecraft.client.multiplayer.ClientLevel;
import net.minecraft.client.multiplayer.ClientPacketListener;
import net.minecraft.client.multiplayer.PlayerInfo;
import net.minecraft.client.player.AbstractClientPlayer;
import net.minecraft.client.player.LocalPlayer;
import net.minecraft.core.BlockPos;
import net.minecraft.core.Holder;
import net.minecraft.core.Registry;
import net.minecraft.core.RegistryAccess;
import net.minecraft.core.RegistrySynchronization;
import net.minecraft.nbt.NbtOps;
import net.minecraft.network.FriendlyByteBuf;
import net.minecraft.network.RegistryFriendlyByteBuf;
import net.minecraft.network.chat.Component;
import net.minecraft.network.codec.StreamCodec;
import net.minecraft.network.protocol.Packet;
import net.minecraft.network.protocol.common.ClientboundUpdateTagsPacket;
import net.minecraft.network.protocol.configuration.ClientboundRegistryDataPacket;
import net.minecraft.network.protocol.game.*;
import net.minecraft.network.syncher.SynchedEntityData;
import net.minecraft.resources.Identifier;
import net.minecraft.resources.ResourceKey;
import net.minecraft.sounds.SoundEvent;
import net.minecraft.sounds.SoundSource;
import net.minecraft.tags.TagNetworkSerialization;
import net.minecraft.world.InteractionHand;
import net.minecraft.world.clock.ClockNetworkState;
import net.minecraft.world.clock.WorldClock;
import net.minecraft.world.entity.Entity;
import net.minecraft.world.entity.EquipmentSlot;
import net.minecraft.world.entity.LivingEntity;
import net.minecraft.world.entity.PositionPath;
import net.minecraft.world.flag.FeatureFlags;
import net.minecraft.world.item.ItemStack;
import net.minecraft.world.item.component.SwingAnimation;
import net.minecraft.world.level.ChunkPos;
import net.minecraft.world.level.GameType;
import net.minecraft.world.level.chunk.LevelChunk;
import net.minecraft.world.level.chunk.status.ChunkStatus;
import net.minecraft.world.level.saveddata.maps.MapItemSavedData;
import net.minecraft.world.scores.DisplaySlot;
import net.minecraft.world.scores.Objective;
import net.minecraft.world.scores.PlayerScoreEntry;
import net.minecraft.world.scores.PlayerTeam;
import net.minecraft.world.scores.Scoreboard;

/**
 * Records what you see: every packet the world is made of, as the game handles it, plus your own player, which the
 * server never sends back. Starting mid-game first writes the world as it is right now as packets. Main thread only.
 */
final class ReplayRecorder {
   /** Above 0 while the game handles a packet: sounds and effects made then are already in the recording. */
   static int handling;

   // What the server said earlier that can't be read back from the world. Tracked all the time.
   private static ClientboundLoginPacket login;
   private static CommonPlayerSpawnInfo spawn;
   private static int centerX;
   private static int centerZ;
   private static int radius;
   private static final Map<Integer, Integer> SPAWN_DATA = new HashMap<>();
   private static final Map<Holder<WorldClock>, Clock> CLOCKS = new HashMap<>();

   private record Clock(ClockNetworkState state, long gameTime) {
   }

   /** One thing being written: the recording, or a stretch of the replay buffer. */
   private static final class Track {
      final ReplayFile.Sink out;
      /** How long it may work on writing chunks each tick. */
      final long chunkNanos;
      /** Chunks still to be written; the clock starts when this is empty. */
      ArrayDeque<ChunkPos> chunks = new ArrayDeque<>();
      boolean ready;
      boolean paused;
      int tick;
      LocalPlayer self;
      List<SynchedEntityData.DataValue<?>> selfData = List.of();
      final EnumMap<EquipmentSlot, ItemStack> selfGear = new EnumMap<>(EquipmentSlot.class);

      Track(ReplayFile.Sink out, long chunkNanos) {
         this.out = out;
         this.chunkNanos = chunkNanos;
      }
   }

   private static Track recording;
   private static StreamCodec<ByteBuf, Packet<? super ClientGamePacketListener>> codec;
   private static final ByteBuf BUF = Unpooled.buffer(1 << 16);
   private static ClientPacketListener listener;
   private static boolean warned;

   // Replay buffer. Writing the world down takes a moment, so one stretch covers minutes, and the next starts before the old one goes.
   private static final int STRETCH = 5 * 60 * 20;
   private static final ArrayDeque<Track> BUFFER = new ArrayDeque<>();
   private static int bufferWait;
   /** The server the buffer gave up on. */
   private static ClientPacketListener bufferFailed;

   /** Registries and tags don't change while you are on a server, and packing them is the slow part of starting. */
   private record Packed(ClientPacketListener from, List<ReplayFile.Record> records) {
   }

   private static Packed packed;

   // Auto record / carry on after a server switch.
   private static ClientPacketListener decided;
   private static boolean resume;
   private static int settled;

   private ReplayRecorder() {
   }

   static boolean active() {
      return recording != null;
   }

   static boolean paused() {
      return recording != null && recording.paused;
   }

   static int ticks() {
      return recording == null ? 0 : recording.tick;
   }

   static void setPaused(boolean value) {
      if (recording != null) {
         recording.paused = value;
      }
   }

   // ------------------------------------------------------------- start / stop

   private static String serverName(Minecraft mc) {
      return mc.getCurrentServer() != null ? mc.getCurrentServer().ip
         : mc.getSingleplayerServer() != null ? mc.getSingleplayerServer().getWorldData().getLevelName() : "World";
   }

   /** Why nothing can be recorded right now, or null. */
   private static String problem(Minecraft mc) {
      if (mc.level == null || mc.player == null || mc.getConnection() == null) {
         return "Join a world or server first.";
      }
      return login == null || spawn == null ? "Couldn't start. Rejoin the server and try again." : null;
   }

   private static boolean diskFull() throws java.io.IOException {
      return Files.createDirectories(ReplayFile.folder()).toFile().getUsableSpace() < 500L << 20;
   }

   /** Writes the world as it is now to a new track. */
   private static void begin(Minecraft mc, Track t) {
      ClientPacketListener connection = mc.getConnection();
      if (connection != listener || codec == null) {
         codec = GameProtocols.CLIENTBOUND_TEMPLATE.bind(RegistryFriendlyByteBuf.decorator(connection.registryAccess())).codec();
         listener = connection;
      }
      if (packed == null || packed.from != connection) {
         packed = new Packed(connection, packRegistries(mc, connection.registryAccess()));
      }
      warned = false;
      packed.records.forEach(r -> t.out.add(0, r.kind(), r.data()));
      writeWorld(t, mc, connection);
   }

   /** Returns an error for the player, or null when recording started. */
   static String start(Minecraft mc) {
      String problem = problem(mc);
      if (problem != null) {
         return problem;
      }
      ReplayFile.Writer writer = null;
      try {
         if (diskFull()) {
            return "Not enough disk space to record.";
         }
         writer = new ReplayFile.Writer(serverName(mc), mc.player.getId());
         Track t = new Track(writer, 6_000_000L);
         begin(mc, t);
         recording = t;
         decided = mc.getConnection();
         return null;
      } catch (Exception e) {
         XClientHudClient.LOGGER.error("Could not start the replay", e);
         if (writer != null) {
            writer.finish(0, false);
         }
         return "Couldn't start recording. See the game log.";
      }
   }

   /** Stops and saves. Returns false when there was nothing worth keeping. */
   static boolean stop() {
      Track t = recording;
      if (t == null) {
         return false;
      }
      recording = null;
      boolean keep = t.ready && t.tick >= 20;
      ((ReplayFile.Writer)t.out).finish(t.tick, keep);
      return keep;
   }

   // ------------------------------------------------------------- replay buffer

   static boolean buffering() {
      return !BUFFER.isEmpty();
   }

   /** Saves the last stretch of play. Returns what to tell the player. */
   static String saveBuffer() {
      Track t = BUFFER.peekFirst();
      if (t == null || t.tick < 20) {
         return "The replay buffer is still starting. Try again in a moment.";
      }
      int from = Math.max(0, t.tick - ReplaySettings.bufferSeconds() * 20);
      ((ReplayFile.Buffer)t.out).save(from, t.tick);
      return "Saved the last " + ReplaySettings.length((t.tick - from) / 20) + ".";
   }

   static void dropBuffer() {
      BUFFER.forEach(t -> ((ReplayFile.Buffer)t.out).end());
      BUFFER.clear();
      bufferWait = 0;
   }

   private static void tickBuffer(Minecraft mc) {
      if (!Replay.enabled() || !ReplaySettings.buffer()) {
         // A whole second, not just the moment the settings file is being rewritten.
         if (!BUFFER.isEmpty() && ++bufferWait > 20) {
            dropBuffer();
         }
         return;
      }
      if (BUFFER.isEmpty()) {
         if (mc.getConnection() != bufferFailed && problem(mc) == null && ++bufferWait > 40) {
            startStretch(mc);
         }
         return;
      }
      bufferWait = 0;
      for (Track t : BUFFER) {
         if (t.out.failed()) {
            bufferFailed = mc.getConnection();
            dropBuffer();
            Replay.say("The replay buffer stopped: couldn't write the file.");
            return;
         }
         if (t.ready) {
            t.tick++;
            writeSelf(t, mc, true);
         } else {
            writeChunks(t, mc);
         }
      }
      Track newest = BUFFER.peekLast();
      if (BUFFER.size() > 1) {
         if (newest.tick >= ReplaySettings.bufferSeconds() * 20) {
            ((ReplayFile.Buffer)BUFFER.removeFirst().out).end();
         }
      } else if (newest.tick >= STRETCH) {
         startStretch(mc);
      }
   }

   private static void startStretch(Minecraft mc) {
      bufferWait = 0;
      ReplayFile.Buffer out = null;
      try {
         if (diskFull()) {
            bufferFailed = mc.getConnection();
            dropBuffer();
            Replay.say("The replay buffer is off: your disk is almost full.");
            return;
         }
         out = new ReplayFile.Buffer(serverName(mc), mc.player.getId());
         Track t = new Track(out, 2_000_000L);
         begin(mc, t);
         BUFFER.addLast(t);
      } catch (Exception e) {
         XClientHudClient.LOGGER.error("Could not start the replay buffer", e);
         if (out != null) {
            out.end();
         }
         bufferFailed = mc.getConnection();
         dropBuffer();
         Replay.say("The replay buffer couldn't start. See the game log.");
      }
   }

   // ------------------------------------------------------------- writing

   @SuppressWarnings("unchecked")
   private static byte[] encode(Packet<?> packet) {
      try {
         BUF.clear();
         codec.encode(BUF, (Packet<? super ClientGamePacketListener>)packet);
         return ReplayFile.bytes(BUF);
      } catch (Exception e) {
         if (!warned) {
            warned = true;
            XClientHudClient.LOGGER.warn("Left {} out of the replay (only the first is logged)", packet.getClass().getSimpleName(), e);
         }
         return null;
      }
   }

   private static void packet(Track t, Packet<?> packet) {
      byte[] data = encode(packet);
      if (data != null) {
         t.out.add(t.tick, ReplayFile.PACKET, data);
      }
   }

   /** To everything being written, encoded once. own = made by your own game, which only counts once the world is written. */
   private static void everywhere(Packet<?> packet, boolean own) {
      byte[] data = null;
      Track[] tracks = BUFFER.toArray(new Track[BUFFER.size() + 1]);
      tracks[tracks.length - 1] = recording;
      for (Track t : tracks) {
         if (t == null || own && !t.ready || t.paused && (own || ReplayPackets.momentary(packet))) {
            continue;
         }
         if (data == null && (data = encode(packet)) == null) {
            return;
         }
         t.out.add(t.tick, ReplayFile.PACKET, data);
      }
   }

   private static List<ReplayFile.Record> packRegistries(Minecraft mc, RegistryAccess.Frozen registries) {
      List<ReplayFile.Record> out = new ArrayList<>();
      out.add(new ReplayFile.Record(0, ReplayFile.FEATURES, FeatureFlags.REGISTRY.toNames(mc.level.enabledFeatures()).stream().map(Identifier::toString)
         .collect(Collectors.joining("\n")).getBytes(StandardCharsets.UTF_8)));
      RegistrySynchronization.packRegistries(registries.createSerializationContext(NbtOps.INSTANCE), registries, Set.of(), (key, entries) -> {
         FriendlyByteBuf buf = new FriendlyByteBuf(Unpooled.buffer());
         ClientboundRegistryDataPacket.STREAM_CODEC.encode(buf, new ClientboundRegistryDataPacket(key, entries));
         out.add(new ReplayFile.Record(0, ReplayFile.REGISTRY, ReplayFile.bytes(buf)));
      });
      Map<ResourceKey<? extends Registry<?>>, TagNetworkSerialization.NetworkPayload> tags = new HashMap<>();
      registries.registries().forEach(entry -> {
         TagNetworkSerialization.NetworkPayload payload = tags(entry.value());
         if (!payload.isEmpty()) {
            tags.put(entry.key(), payload);
         }
      });
      FriendlyByteBuf buf = new FriendlyByteBuf(Unpooled.buffer());
      ClientboundUpdateTagsPacket.STREAM_CODEC.encode(buf, new ClientboundUpdateTagsPacket(tags));
      out.add(new ReplayFile.Record(0, ReplayFile.TAGS, ReplayFile.bytes(buf)));
      return out;
   }

   private static <T> TagNetworkSerialization.NetworkPayload tags(Registry<T> registry) {
      Map<Identifier, IntList> out = new HashMap<>();
      registry.getTags().forEach(tag -> {
         IntArrayList ids = new IntArrayList();
         for (Holder<T> holder : tag) {
            ids.add(registry.getId(holder.value()));
         }
         out.put(tag.key().location(), ids);
      });
      return new TagNetworkSerialization.NetworkPayload(out);
   }

   private static void writeWorld(Track t, Minecraft mc, ClientPacketListener connection) {
      ClientLevel level = mc.level;
      packet(t, new ClientboundLoginPacket(mc.player.getId(), login.hardcore(), login.levels(), login.maxPlayers(), radius, login.simulationDistance(),
         login.reducedDebugInfo(), login.showDeathScreen(), login.doLimitedCrafting(), spawn, login.onlineMode(), login.enforcesSecureChat()));
      writePlayerList(t, connection, level);

      long now = level.getGameTime();
      Map<Holder<WorldClock>, ClockNetworkState> clocks = new HashMap<>();
      CLOCKS.forEach((clock, c) -> clocks.put(clock, new ClockNetworkState(c.state.totalTicks() + (long)((now - c.gameTime) * c.state.rate()),
         c.state.partialTick(), c.state.rate())));
      packet(t, new ClientboundSetTimePacket(now, clocks));
      packet(t, new ClientboundInitializeBorderPacket(level.getWorldBorder()));
      if (level.getRainLevel(1.0F) > 0.0F) {
         packet(t, new ClientboundGameEventPacket(ClientboundGameEventPacket.START_RAINING, 0.0F));
         packet(t, new ClientboundGameEventPacket(ClientboundGameEventPacket.RAIN_LEVEL_CHANGE, level.getRainLevel(1.0F)));
         packet(t, new ClientboundGameEventPacket(ClientboundGameEventPacket.THUNDER_LEVEL_CHANGE, level.getThunderLevel(1.0F)));
      }
      writeScoreboard(t, level.getScoreboard());
      ((BossEventsAccessor)mc.gui.hud.getBossOverlay()).xclienthud$events().values().forEach(b -> packet(t, ClientboundBossEventPacket.createAddPacket(b)));
      ((LevelMapDataAccessor)level).xclienthud$mapData().forEach((id, map) -> packet(t, new ClientboundMapItemDataPacket(id, map.scale, map.locked,
         Optional.empty(), Optional.of(new MapItemSavedData.MapPatch(0, 0, 128, 128, map.colors.clone())))));

      packet(t, new ClientboundSetChunkCacheCenterPacket(centerX, centerZ));
      packet(t, new ClientboundGameEventPacket(ClientboundGameEventPacket.LEVEL_CHUNKS_LOAD_START, 0.0F));
      for (Entity e : level.entitiesForRendering()) {
         if (e != mc.player) {
            writeEntity(t, e);
         }
      }
      for (Entity e : level.entitiesForRendering()) {
         if (!e.getPassengers().isEmpty()) {
            packet(t, new ClientboundSetPassengersPacket(e));
         }
      }

      ChunkPos here = mc.player.chunkPosition();
      List<ChunkPos> near = new ArrayList<>();
      int r = radius + 3;
      for (int x = centerX - r; x <= centerX + r; x++) {
         for (int z = centerZ - r; z <= centerZ + r; z++) {
            near.add(new ChunkPos(x, z));
         }
      }
      near.sort(Comparator.comparingInt(c -> c.getChessboardDistance(here)));
      t.chunks = new ArrayDeque<>(near);
   }

   private static void writePlayerList(Track t, ClientPacketListener connection, ClientLevel level) {
      List<ClientboundPlayerInfoUpdatePacket.Entry> entries = new ArrayList<>();
      for (PlayerInfo p : connection.getOnlinePlayers()) {
         entries.add(new ClientboundPlayerInfoUpdatePacket.Entry(p.getProfile().id(), p.getProfile(), connection.getListedOnlinePlayers().contains(p), p.getLatency(),
            p.getGameMode(), p.getTabListDisplayName(), p.showHat(), p.getTabListOrder(), null));
      }
      // Servers take NPCs off the player list after spawning them, but a player can't be spawned without an entry.
      for (AbstractClientPlayer p : level.players()) {
         if (connection.getPlayerInfo(p.getUUID()) == null) {
            entries.add(new ClientboundPlayerInfoUpdatePacket.Entry(p.getUUID(), p.getGameProfile(), false, 0, GameType.SURVIVAL, null, true, 0, null));
         }
      }
      packet(t, playerInfo(entries));
   }

   static ClientboundPlayerInfoUpdatePacket playerInfo(List<ClientboundPlayerInfoUpdatePacket.Entry> entries) {
      EnumSet<ClientboundPlayerInfoUpdatePacket.Action> actions = EnumSet.allOf(ClientboundPlayerInfoUpdatePacket.Action.class);
      actions.remove(ClientboundPlayerInfoUpdatePacket.Action.INITIALIZE_CHAT);
      ClientboundPlayerInfoUpdatePacket packet = new ClientboundPlayerInfoUpdatePacket(actions, List.of());
      ((PlayerInfoEntriesAccessor)packet).xclienthud$setEntries(entries);
      return packet;
   }

   private static void writeScoreboard(Track t, Scoreboard board) {
      for (Objective o : board.getObjectives()) {
         packet(t, new ClientboundSetObjectivePacket(o, ClientboundSetObjectivePacket.METHOD_ADD));
         for (PlayerScoreEntry s : board.listPlayerScores(o)) {
            packet(t, new ClientboundSetScorePacket(s.owner(), o.getName(), s.value(), Optional.ofNullable(s.display()), Optional.ofNullable(s.numberFormatOverride())));
         }
      }
      for (DisplaySlot slot : DisplaySlot.values()) {
         if (board.getDisplayObjective(slot) != null) {
            packet(t, new ClientboundSetDisplayObjectivePacket(slot, board.getDisplayObjective(slot)));
         }
      }
      for (PlayerTeam team : board.getPlayerTeams()) {
         packet(t, ClientboundSetPlayerTeamPacket.createAddOrModifyPacket(team, true));
      }
   }

   private static void writeEntity(Track t, Entity e) {
      packet(t, new ClientboundAddEntityPacket(e.getId(), e.getUUID(), e.getX(), e.getY(), e.getZ(), e.getXRot(), e.getYRot(), e.getType(),
         SPAWN_DATA.getOrDefault(e.getId(), 0), e.getDeltaMovement(), e.getYHeadRot()));
      List<SynchedEntityData.DataValue<?>> data = e.getEntityData().getNonDefaultValues();
      if (data != null) {
         packet(t, new ClientboundSetEntityDataPacket(e.getId(), data));
      }
      if (e instanceof LivingEntity living) {
         packet(t, new ClientboundUpdateAttributesPacket(e.getId(), living.getAttributes().getSyncableAttributes()));
         List<Pair<EquipmentSlot, ItemStack>> gear = new ArrayList<>();
         for (EquipmentSlot slot : EquipmentSlot.values()) {
            ItemStack stack = living.getItemBySlot(slot);
            if (!stack.isEmpty()) {
               gear.add(Pair.of(slot, stack.copy()));
            }
         }
         if (!gear.isEmpty()) {
            packet(t, new ClientboundSetEquipmentPacket(e.getId(), gear));
         }
      }
   }

   // ------------------------------------------------------------- every packet

   /** Every packet the game is about to handle. */
   static void onPacket(Packet<?> packet, ClientPacketListener from) {
      if (packet instanceof ClientboundBundlePacket bundle) {
         for (Packet<?> sub : bundle.subPackets()) {
            onPacket(sub, from);
         }
         return;
      }
      if (packet instanceof ClientboundStartConfigurationPacket || packet instanceof ClientboundLoginPacket) {
         // Another server behind the same address: new world, new file.
         resume |= active();
         stop();
         dropBuffer();
         listener = null;
         packed = null;
      } else if (packet instanceof ClientboundUpdateTagsPacket) {
         packed = null;
      }
      track(packet);
      if (!active() && !buffering() || from != listener || ReplayPackets.personal(packet) || aboutSelf(packet)) {
         return;
      }
      if (packet instanceof ClientboundPlayerChatPacket chat) {
         // Signed chat only checks out in the session it was sent in; keep what it said.
         Component text = chat.unsignedContent().orElseGet(() -> Component.literal(chat.body().content()));
         packet = new ClientboundSystemChatPacket(chat.chatType().decorate(text), false);
      }
      everywhere(packet, false);
   }

   private static int selfId() {
      LocalPlayer p = Minecraft.getInstance().player;
      return p == null ? Integer.MIN_VALUE : p.getId();
   }

   /** Moves and data for your own player: writeSelf records those from the game itself. */
   private static boolean aboutSelf(Packet<?> packet) {
      int id = selfId();
      return packet instanceof ClientboundSetEntityDataPacket d && d.id() == id || packet instanceof ClientboundSetEntityMotionPacket m && m.id() == id
         || packet instanceof ClientboundEntityPositionSyncPacket s && s.id() == id || packet instanceof ClientboundTeleportEntityPacket t && t.id() == id;
   }

   private static void track(Packet<?> packet) {
      switch (packet) {
         case ClientboundLoginPacket p -> {
            login = p;
            spawn = p.commonPlayerSpawnInfo();
            radius = p.chunkRadius();
            SPAWN_DATA.clear();
            CLOCKS.clear();
         }
         case ClientboundRespawnPacket p -> {
            spawn = p.commonPlayerSpawnInfo();
            SPAWN_DATA.clear();
         }
         case ClientboundSetChunkCacheCenterPacket p -> {
            centerX = p.getX();
            centerZ = p.getZ();
         }
         case ClientboundSetChunkCacheRadiusPacket p -> radius = p.getRadius();
         case ClientboundSetTimePacket p -> p.clockUpdates().forEach((clock, state) -> CLOCKS.put(clock, new Clock(state, p.gameTime())));
         case ClientboundAddEntityPacket p -> {
            if (p.getData() != 0) {
               SPAWN_DATA.put(p.getId(), p.getData());
            } else {
               SPAWN_DATA.remove(p.getId());
            }
         }
         case ClientboundRemoveEntitiesPacket p -> p.entityIds().forEach((int id) -> SPAWN_DATA.remove(id));
         default -> {
         }
      }
   }

   // ------------------------------------------------------------- your own player

   private static int offFor;

   /** End of every client tick. */
   static void tick(Minecraft mc) {
      ClientPacketListener connection = mc.getConnection();
      if ((active() || buffering()) && (mc.level == null || mc.player == null || connection != listener)) {
         // Gone from that world: save what there is.
         stop();
         dropBuffer();
      }
      tickBuffer(mc);
      if (active()) {
         tickRecording(mc);
         return;
      }
      if (connection == null) {
         settled = 0;
         resume = false;
         return;
      }
      // Two seconds in, once the world is there.
      if (connection != decided && mc.level != null && mc.gui.screen() == null && ++settled > 40) {
         decided = connection;
         settled = 0;
         if (Replay.enabled() && (resume || ReplaySettings.autoRecord())) {
            String error = start(mc);
            Replay.say(error != null ? error : "Recording a replay.");
         }
         resume = false;
      }
   }

   private static void tickRecording(Minecraft mc) {
      Track t = recording;
      if (t.out.failed()) {
         stop();
         Replay.say("Replay stopped: couldn't write the file.");
         return;
      }
      // Off for a whole second, not just for the moment the settings file is being rewritten.
      offFor = Replay.enabled() ? 0 : offFor + 1;
      if (offFor > 20) {
         offFor = 0;
         stop();
         Replay.say("Replay saved. The Replay module was turned off.");
         return;
      }
      if (!t.ready) {
         writeChunks(t, mc);
         return;
      }
      if (t.paused) {
         writeSelf(t, mc, false);
         return;
      }
      t.tick++;
      writeSelf(t, mc, true);
      int limit = ReplaySettings.limitMinutes();
      if (limit > 0 && t.tick >= limit * 1200) {
         stop();
         Replay.say("Replay saved. It reached your " + limit + " minute limit.");
      } else if (t.tick % 200 == 0 && ReplayFile.folder().toFile().getUsableSpace() < 300L << 20) {
         stop();
         Replay.say("Replay saved. Your disk is almost full.");
      }
   }

   private static void writeChunks(Track t, Minecraft mc) {
      long until = System.nanoTime() + t.chunkNanos;
      ClientLevel level = mc.level;
      while (!t.chunks.isEmpty() && System.nanoTime() < until) {
         ChunkPos pos = t.chunks.poll();
         LevelChunk chunk = level.getChunkSource().getChunk(pos.x(), pos.z(), ChunkStatus.FULL, false);
         if (chunk != null) {
            try {
               packet(t, new ClientboundLevelChunkWithLightPacket(chunk, level.getLightEngine(), null, null));
            } catch (Exception e) {
               XClientHudClient.LOGGER.warn("Left chunk {} out of the replay", pos, e);
            }
         }
      }
      if (t.chunks.isEmpty()) {
         writeSelf(t, mc, true);
         t.out.add(t.tick, ReplayFile.READY, new byte[0]);
         t.ready = true;
      }
   }

   private static void writeSelf(Track t, Minecraft mc, boolean moved) {
      LocalPlayer p = mc.player;
      int id = p.getId();
      if (p != t.self) {
         // First time, or a new player object after dying or changing dimension.
         if (t.self != null) {
            packet(t, new ClientboundRemoveEntitiesPacket(id));
         }
         t.self = p;
         t.selfData = List.of();
         t.selfGear.clear();
         writeEntity(t, p);
      }
      List<SynchedEntityData.DataValue<?>> data = new ArrayList<>();
      for (SynchedEntityData.DataItem<?> item : ((EntityDataItemsAccessor)p.getEntityData()).xclienthud$items()) {
         data.add(item.value());
      }
      if (!data.equals(t.selfData)) {
         List<SynchedEntityData.DataValue<?>> changed = new ArrayList<>(data);
         changed.removeAll(t.selfData);
         packet(t, new ClientboundSetEntityDataPacket(id, changed));
         t.selfData = data;
      }
      List<Pair<EquipmentSlot, ItemStack>> gear = new ArrayList<>();
      for (EquipmentSlot slot : EquipmentSlot.values()) {
         ItemStack stack = p.getItemBySlot(slot);
         if (!ItemStack.matches(stack, t.selfGear.getOrDefault(slot, ItemStack.EMPTY))) {
            t.selfGear.put(slot, stack.copy());
            gear.add(Pair.of(slot, stack.copy()));
         }
      }
      if (!gear.isEmpty()) {
         packet(t, new ClientboundSetEquipmentPacket(id, gear));
      }
      if (!moved) {
         return;
      }
      Entity vehicle = p.getRootVehicle();
      if (vehicle != p && vehicle.isLocalInstanceAuthoritative()) {
         // You steer it, so the server doesn't tell you where it is either.
         packet(t, new ClientboundEntityPositionSyncPacket(vehicle.getId(), PositionPath.of(vehicle.position()), vehicle.getYRot(), vehicle.getXRot(), vehicle.onGround()));
      }
      t.out.add(t.tick, ReplayFile.SELF, new SelfState(id, p.getX(), p.getY(), p.getZ(), p.getYRot(), p.getXRot(), p.getYHeadRot(), p.onGround()).bytes());
   }

   /** Your player at the end of one tick, exact, so first person looks the way it did. */
   record SelfState(int id, double x, double y, double z, float yRot, float xRot, float head, boolean ground) {
      byte[] bytes() {
         ByteBuf b = Unpooled.buffer(41);
         b.writeInt(this.id).writeDouble(this.x).writeDouble(this.y).writeDouble(this.z).writeFloat(this.yRot).writeFloat(this.xRot).writeFloat(this.head)
            .writeBoolean(this.ground);
         return ReplayFile.bytes(b);
      }

      static SelfState read(byte[] data) {
         ByteBuf b = ReplayFile.buf(data);
         return new SelfState(b.readInt(), b.readDouble(), b.readDouble(), b.readDouble(), b.readFloat(), b.readFloat(), b.readFloat(), b.readBoolean());
      }
   }

   // ------------------------------------------------------------- things only your game does

   private static boolean own(Entity source) {
      return handling == 0 && (active() || buffering()) && source != null && source == Minecraft.getInstance().player;
   }

   static void onSwing(LivingEntity who, InteractionHand hand, SwingAnimation animation) {
      if (own(who)) {
         everywhere(new ClientboundSwingAnimationPacket(who, hand, animation), true);
      }
   }

   static void onSound(Entity source, double x, double y, double z, Holder<SoundEvent> sound, SoundSource category, float volume, float pitch, long seed) {
      if (own(source)) {
         everywhere(new ClientboundSoundPacket(sound, category, x, y, z, volume, pitch, seed), true);
      }
   }

   static void onLevelEvent(Entity source, int type, BlockPos pos, int data) {
      if (own(source)) {
         everywhere(new ClientboundLevelEventPacket(type, pos, data, false), true);
      }
   }

   static void onBreaking(int who, BlockPos pos, int progress) {
      if (who == selfId() && own(Minecraft.getInstance().player)) {
         everywhere(new ClientboundBlockDestructionPacket(who, pos, progress), true);
      }
   }

   /** The game is closing: finish the file first. */
   static void close() {
      Track t = recording;
      List<Track> buffer = List.copyOf(BUFFER);
      stop();
      dropBuffer();
      if (t != null) {
         ((ReplayFile.Writer)t.out).join(5000L);
      }
      buffer.forEach(b -> ((ReplayFile.Buffer)b.out).join(5000L));
   }
}
