package com.xclienthud.replay;

import com.google.gson.JsonObject;
import com.google.gson.JsonParser;
import com.xclienthud.XClientHudClient;
import io.netty.buffer.ByteBuf;
import io.netty.buffer.Unpooled;
import java.io.BufferedInputStream;
import java.io.BufferedOutputStream;
import java.io.DataInputStream;
import java.io.EOFException;
import java.io.IOException;
import java.io.InputStream;
import java.io.OutputStream;
import java.nio.channels.Channels;
import java.nio.channels.FileChannel;
import java.nio.channels.FileLock;
import java.nio.charset.StandardCharsets;
import java.nio.file.DirectoryStream;
import java.nio.file.Files;
import java.nio.file.Path;
import java.nio.file.StandardOpenOption;
import java.time.LocalDateTime;
import java.time.format.DateTimeFormatter;
import java.util.ArrayList;
import java.util.Comparator;
import java.util.List;
import java.util.concurrent.LinkedBlockingQueue;
import java.util.zip.Deflater;
import java.util.zip.DeflaterOutputStream;
import java.util.zip.InflaterInputStream;
import java.util.zip.ZipEntry;
import java.util.zip.ZipFile;
import java.util.zip.ZipInputStream;
import java.util.zip.ZipOutputStream;
import net.minecraft.SharedConstants;
import net.minecraft.client.Minecraft;

/**
 * A replay: a zip in .xclient/replays holding packets.bin (records in order) and meta.json (server, date, length).
 * Each record is: ticks since the last record, kind, length, bytes. Numbers are 7-bit varints.
 */
public final class ReplayFile {
   public static final String EXT = ".xreplay";
   private static final String PART = ".part";
   private static final String BUFFER = ".buffer";
   /** A byte far past the end: locked while recording, so another running game leaves the file alone. */
   private static final long LOCK_AT = Long.MAX_VALUE - 1L;
   static final int FORMAT = 1;

   static final int PACKET = 0;
   /** Where the recording player was this tick (the server never sends that back). */
   static final int SELF = 1;
   static final int REGISTRY = 2;
   static final int TAGS = 3;
   static final int FEATURES = 4;
   /** The world as it was when recording started ends here; the clock starts. */
   static final int READY = 5;

   private ReplayFile() {
   }

   public record Record(int tick, int kind, byte[] data) {
   }

   public record Info(Path path, String name, String server, long date, int ticks, String version, int format, int selfId, long size) {
      public boolean playable() {
         return this.format == FORMAT && this.version.equals(gameVersion());
      }
   }

   static String gameVersion() {
      return SharedConstants.getCurrentVersion().id();
   }

   public static Path folder() {
      return Minecraft.getInstance().gameDirectory.toPath().resolve("replays");
   }

   public static List<Info> list() {
      List<Info> out = new ArrayList<>();
      if (!Files.isDirectory(folder())) {
         return out;
      }
      try (DirectoryStream<Path> files = Files.newDirectoryStream(folder(), "*" + EXT)) {
         for (Path p : files) {
            Info info = read(p);
            if (info != null) {
               out.add(info);
            }
         }
      } catch (IOException e) {
         XClientHudClient.LOGGER.warn("Could not list replays", e);
      }
      out.sort(Comparator.comparingLong(Info::date).reversed());
      return out;
   }

   static Info read(Path p) {
      String file = p.getFileName().toString();
      try (ZipFile zip = new ZipFile(p.toFile()); InputStream in = zip.getInputStream(zip.getEntry("meta.json"))) {
         JsonObject o = JsonParser.parseString(new String(in.readAllBytes(), StandardCharsets.UTF_8)).getAsJsonObject();
         return new Info(p, file.substring(0, file.length() - EXT.length()), o.get("server").getAsString(), o.get("date").getAsLong(),
            o.get("ticks").getAsInt(), o.get("minecraft").getAsString(), o.get("format").getAsInt(), o.get("self").getAsInt(), Files.size(p));
      } catch (Exception e) {
         XClientHudClient.LOGGER.warn("Not a readable replay: {} ({})", file, e.toString());
         return null;
      }
   }

   /** A file name Windows accepts, or "" when nothing is left of it. */
   static String cleanName(String name) {
      String s = name.replaceAll("[\\\\/:*?\"<>|\\p{Cntrl}]", "").strip();
      if (s.length() > 80) {
         s = s.substring(0, 80).strip();
      }
      while (s.endsWith(".")) {
         s = s.substring(0, s.length() - 1).strip();
      }
      return s;
   }

   static Path free(String name) {
      Path p = folder().resolve(name + EXT);
      for (int i = 2; Files.exists(p); i++) {
         p = folder().resolve(name + " (" + i + ")" + EXT);
      }
      return p;
   }

   private static byte[] meta(String server, long date, int ticks, String version, int self) {
      JsonObject o = new JsonObject();
      o.addProperty("format", FORMAT);
      o.addProperty("minecraft", version);
      o.addProperty("server", server);
      o.addProperty("date", date);
      o.addProperty("ticks", ticks);
      o.addProperty("self", self);
      return o.toString().getBytes(StandardCharsets.UTF_8);
   }

   /** Saves recordings the game never got to finish (crash, power cut). */
   static void recover() {
      if (!Files.isDirectory(folder())) {
         return;
      }
      try {
         sweepBuffers();
      } catch (IOException e) {
         XClientHudClient.LOGGER.warn("Could not clean up old replay buffers", e);
      }
      try (DirectoryStream<Path> files = Files.newDirectoryStream(folder(), "*" + PART)) {
         for (Path p : files) {
            boolean done = false;
            try (FileChannel channel = FileChannel.open(p, StandardOpenOption.READ, StandardOpenOption.WRITE);
               FileLock lock = channel.tryLock(LOCK_AT, 1L, false)) {
               if (lock != null) {
                  recover(p, Channels.newInputStream(channel));
                  done = true;
               }
            } catch (Exception e) {
               XClientHudClient.LOGGER.warn("Could not recover {}", p, e);
            }
            if (done) {
               Files.deleteIfExists(p);
            }
         }
      } catch (IOException e) {
         XClientHudClient.LOGGER.warn("Could not look for unfinished replays", e);
      }
   }

   /** Buffers left behind by a crash are worth nothing. */
   private static void sweepBuffers() throws IOException {
      try (DirectoryStream<Path> files = Files.newDirectoryStream(folder(), "*" + BUFFER)) {
         for (Path p : files) {
            boolean unused;
            try (FileChannel channel = FileChannel.open(p, StandardOpenOption.WRITE); FileLock lock = channel.tryLock(LOCK_AT, 1L, false)) {
               unused = lock != null;
            } catch (Exception e) {
               // In use, possibly by this very game.
               unused = false;
            }
            if (unused) {
               Files.deleteIfExists(p);
            }
         }
      }
   }

   private static void recover(Path part, InputStream file) throws IOException {
      String name = part.getFileName().toString();
      name = name.substring(0, name.length() - PART.length());
      Path tmp = part.resolveSibling(name + ".recovering");
      long date = Files.getLastModifiedTime(part).toMillis();
      int ticks = 0;
      int self = 0;
      boolean ready = false;
      String server = "Recovered";
      String version = "";
      ZipInputStream in = new ZipInputStream(new BufferedInputStream(file));
      try (ZipOutputStream out = new ZipOutputStream(new BufferedOutputStream(Files.newOutputStream(tmp)))) {
         try {
            for (ZipEntry e; (e = in.getNextEntry()) != null; ) {
               if (e.getName().equals("start.json")) {
                  JsonObject o = JsonParser.parseString(new String(in.readAllBytes(), StandardCharsets.UTF_8)).getAsJsonObject();
                  server = o.get("server").getAsString();
                  date = o.get("date").getAsLong();
                  version = o.get("minecraft").getAsString();
                  self = o.get("self").getAsInt();
               } else if (e.getName().equals("packets.bin")) {
                  out.putNextEntry(new ZipEntry("packets.bin"));
                  Reader r = new Reader(in);
                  for (Record rec; (rec = r.next()) != null; ) {
                     write(out, rec.tick - ticks, rec.kind, rec.data);
                     ticks = rec.tick;
                     ready |= rec.kind == READY;
                  }
                  break;
               }
            }
         } catch (IOException cutOff) {
            // the file stops mid-record: everything before it is fine
         }
         if (ready) {
            out.closeEntry();
         }
         out.putNextEntry(new ZipEntry("meta.json"));
         out.write(meta(server, date, ticks, version, self));
         out.closeEntry();
      }
      if (ready && ticks > 20) {
         Files.move(tmp, free(name));
      } else {
         Files.delete(tmp);
      }
   }

   private static void varint(OutputStream out, int v) throws IOException {
      while ((v & ~0x7F) != 0) {
         out.write(v & 0x7F | 0x80);
         v >>>= 7;
      }
      out.write(v);
   }

   private static void write(OutputStream out, int wait, int kind, byte[] data) throws IOException {
      varint(out, wait);
      out.write(kind);
      varint(out, data.length);
      out.write(data);
   }

   /** Where the recorder puts what it records. */
   interface Sink {
      void add(int tick, int kind, byte[] data);

      boolean failed();
   }

   private static FileChannel create(Path file) throws IOException {
      FileChannel channel = FileChannel.open(file, StandardOpenOption.CREATE, StandardOpenOption.TRUNCATE_EXISTING, StandardOpenOption.WRITE);
      channel.tryLock(LOCK_AT, 1L, false);
      return channel;
   }

   private static String nameFor(String server) {
      return cleanName(LocalDateTime.now().format(DateTimeFormatter.ofPattern("yyyy-MM-dd HH.mm.ss")) + " " + server);
   }

   /**
    * The replay buffer: a temporary file nobody sees, until a piece at its end is saved as a replay. The replay still
    * needs everything before that piece to know what the world looks like, so all of it goes in as "before the start".
    */
   static final class Buffer implements Sink {
      private record Save(int from, int to) {
      }

      private static final Object END = new Object();
      private static final java.util.concurrent.atomic.AtomicInteger NUMBER = new java.util.concurrent.atomic.AtomicInteger();
      private final LinkedBlockingQueue<Object> queue = new LinkedBlockingQueue<>();
      private final Path file;
      private final String server;
      private final int self;
      private final Thread thread;
      private volatile boolean failed;

      Buffer(String server, int self) throws IOException {
         this.server = server;
         this.self = self;
         Files.createDirectories(folder());
         this.file = folder().resolve(System.currentTimeMillis() + "-" + NUMBER.incrementAndGet() + BUFFER);
         FileChannel channel = create(this.file);
         this.thread = new Thread(() -> this.run(channel), "X Client replay buffer");
         // Never keeps a closing game open; closing waits for a save by itself.
         this.thread.setDaemon(true);
         this.thread.start();
      }

      @Override
      public void add(int tick, int kind, byte[] data) {
         if (!this.failed) {
            this.queue.add(new Record(tick, kind, data));
         }
      }

      @Override
      public boolean failed() {
         return this.failed;
      }

      /** Saves ticks from..to as a replay, in the background. The buffer carries on. */
      void save(int from, int to) {
         this.queue.add(new Save(from, to));
      }

      /** Finishes what is being saved, then deletes the buffer. */
      void end() {
         this.queue.add(END);
      }

      void join(long millis) {
         try {
            this.thread.join(millis);
         } catch (InterruptedException e) {
            Thread.currentThread().interrupt();
         }
      }

      private void run(FileChannel channel) {
         Deflater deflater = new Deflater(2);
         try (channel; OutputStream out = new BufferedOutputStream(new DeflaterOutputStream(Channels.newOutputStream(channel), deflater, 1 << 14, true), 1 << 16)) {
            int last = 0;
            long count = 0L;
            for (Object o; (o = this.queue.take()) != END; ) {
               if (o instanceof Record r) {
                  write(out, r.tick - last, r.kind, r.data);
                  last = r.tick;
                  count++;
               } else if (o instanceof Save s) {
                  out.flush();
                  try {
                     this.saveNow(s, count);
                  } catch (Exception e) {
                     XClientHudClient.LOGGER.error("Could not save the replay buffer", e);
                     Minecraft.getInstance().execute(() -> Replay.say("Couldn't save the replay. See the game log."));
                  }
               }
            }
         } catch (Exception e) {
            this.failed = true;
            this.queue.clear();
            XClientHudClient.LOGGER.error("The replay buffer stopped", e);
         } finally {
            deflater.end();
         }
         try {
            Files.deleteIfExists(this.file);
         } catch (IOException e) {
            XClientHudClient.LOGGER.warn("Could not delete {}", this.file, e);
         }
      }

      private void saveNow(Save s, long count) throws IOException {
         String name = nameFor(this.server);
         Path part = folder().resolve(name + PART);
         long date = System.currentTimeMillis() - (s.to - s.from) * 50L;
         try (Reader in = new Reader(new BufferedInputStream(new InflaterInputStream(Files.newInputStream(this.file)), 1 << 16));
            ZipOutputStream out = new ZipOutputStream(new BufferedOutputStream(Channels.newOutputStream(create(part)), 1 << 16))) {
            out.setLevel(4);
            out.putNextEntry(new ZipEntry("start.json"));
            out.write(meta(this.server, date, 0, gameVersion(), this.self));
            out.closeEntry();
            out.putNextEntry(new ZipEntry("packets.bin"));
            clip(in, count, s.from, s.to, out);
            out.closeEntry();
            out.putNextEntry(new ZipEntry("meta.json"));
            out.write(meta(this.server, date, s.to - s.from, gameVersion(), this.self));
            out.closeEntry();
         }
         Files.move(part, free(name));
      }
   }

   /** Copies count records so that tick "from" becomes the start. Everything earlier lands on tick 0, which a replay loads before it shows anything. */
   static void clip(Reader in, long count, int from, int to, OutputStream out) throws IOException {
      int last = 0;
      Record self = null;
      for (long i = 0L; i < count; i++) {
         Record r = in.next();
         if (r == null || r.tick > to) {
            break;
         }
         if (r.tick <= from && r.kind == SELF) {
            // Only where you stood at the start matters.
            self = r;
            continue;
         }
         int at = Math.max(0, r.tick - from);
         if (at > 0 && self != null) {
            write(out, 0, SELF, self.data);
            self = null;
         }
         write(out, at - last, r.kind, r.data);
         last = at;
      }
      if (self != null) {
         write(out, 0, SELF, self.data);
      }
   }

   /** Writes on its own thread so compressing never costs the game a frame. */
   static final class Writer implements Sink {
      private static final Record END = new Record(0, -1, new byte[0]);
      private final LinkedBlockingQueue<Record> queue = new LinkedBlockingQueue<>();
      private final Thread thread;
      private final Path part;
      private final String name;
      private final String server;
      private final int self;
      private final long date = System.currentTimeMillis();
      volatile boolean failed;
      private volatile int ticks;
      private volatile boolean keep;

      Writer(String server, int self) throws IOException {
         this.server = server;
         this.self = self;
         this.name = nameFor(server);
         Files.createDirectories(folder());
         this.part = folder().resolve(this.name + PART);
         FileChannel file = create(this.part);
         this.thread = new Thread(() -> this.run(Channels.newOutputStream(file)), "X Client replay writer");
         this.thread.start();
      }

      @Override
      public void add(int tick, int kind, byte[] data) {
         if (!this.failed) {
            this.queue.add(new Record(tick, kind, data));
         }
      }

      @Override
      public boolean failed() {
         return this.failed;
      }

      /** keep = false throws the recording away (it never got past loading the world). */
      void finish(int ticks, boolean keep) {
         this.ticks = ticks;
         this.keep = keep;
         this.queue.add(END);
      }

      boolean done() {
         return !this.thread.isAlive();
      }

      void join(long millis) {
         try {
            this.thread.join(millis);
         } catch (InterruptedException e) {
            Thread.currentThread().interrupt();
         }
      }

      private void run(OutputStream file) {
         try (ZipOutputStream out = new ZipOutputStream(new BufferedOutputStream(file, 1 << 16))) {
            out.setLevel(4);
            out.putNextEntry(new ZipEntry("start.json"));
            out.write(meta(this.server, this.date, 0, gameVersion(), this.self));
            out.closeEntry();
            out.putNextEntry(new ZipEntry("packets.bin"));
            int last = 0;
            for (Record r; (r = this.queue.take()) != END; ) {
               write(out, r.tick - last, r.kind, r.data);
               last = r.tick;
            }
            out.closeEntry();
            out.putNextEntry(new ZipEntry("meta.json"));
            out.write(meta(this.server, this.date, this.ticks, gameVersion(), this.self));
            out.closeEntry();
         } catch (Exception e) {
            this.failed = true;
            this.queue.clear();
            XClientHudClient.LOGGER.error("Replay stopped saving", e);
            return;
         }
         try {
            if (this.keep) {
               Files.move(this.part, free(this.name));
            } else {
               Files.delete(this.part);
            }
         } catch (IOException e) {
            this.failed = true;
            XClientHudClient.LOGGER.error("Could not finish the replay", e);
         }
      }
   }

   /** Reads records in order. */
   static final class Reader implements AutoCloseable {
      private final DataInputStream in;
      private final ZipFile zip;
      private int tick;

      Reader(InputStream in) {
         this.zip = null;
         this.in = new DataInputStream(in);
      }

      Reader(Path path) throws IOException {
         this.zip = new ZipFile(path.toFile());
         this.in = new DataInputStream(new BufferedInputStream(this.zip.getInputStream(this.zip.getEntry("packets.bin")), 1 << 16));
      }

      /** The next record, or null at the end. */
      Record next() throws IOException {
         int first = this.in.read();
         if (first < 0) {
            return null;
         }
         this.tick += this.varint(first);
         int kind = this.in.readUnsignedByte();
         int length = this.varint(this.in.readUnsignedByte());
         if (length < 0 || length > 64 << 20) {
            throw new EOFException("bad record length " + length);
         }
         byte[] data = new byte[length];
         this.in.readFully(data);
         return new Record(this.tick, kind, data);
      }

      private int varint(int b) throws IOException {
         int v = b & 0x7F;
         for (int shift = 7; (b & 0x80) != 0; shift += 7) {
            if (shift > 28) {
               throw new EOFException("bad number");
            }
            b = this.in.readUnsignedByte();
            v |= (b & 0x7F) << shift;
         }
         return v;
      }

      @Override
      public void close() throws IOException {
         this.in.close();
         if (this.zip != null) {
            this.zip.close();
         }
      }
   }

   static byte[] bytes(ByteBuf buf) {
      byte[] out = new byte[buf.readableBytes()];
      buf.readBytes(out);
      return out;
   }

   static ByteBuf buf(byte[] data) {
      return Unpooled.wrappedBuffer(data);
   }
}
