package com.xclienthud;

import com.google.gson.JsonObject;
import com.google.gson.JsonParser;
import java.io.BufferedInputStream;
import java.io.BufferedOutputStream;
import java.io.DataInputStream;
import java.io.DataOutputStream;
import java.io.IOException;
import java.net.InetSocketAddress;
import java.net.Socket;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.concurrent.LinkedBlockingQueue;
import java.util.concurrent.TimeUnit;

/**
 * Media Player HUD: local socket to X Client, the same player the launcher's Video HUD uses. X Client writes its
 * port and a token to %APPDATA%/.xclient/video-bridge.json; we keep (re)connecting while the game runs.
 *
 * Wire format, both ways: [u8 type][u32 length][payload].
 *   type 1: UTF-8 JSON message
 *   type 2: (X Client → mod only) frame: u16 fullW, u16 fullH, u16 x, u16 y, u16 w, u16 h, BGRA rows
 */
public final class MediaBridge {
    private static final int TYPE_JSON = 1;
    private static final int TYPE_FRAME = 2;
    private static final Object POISON = new Object();

    private static final LinkedBlockingQueue<Object> outbox = new LinkedBlockingQueue<>();
    private static volatile boolean connected;

    private MediaBridge() {}

    public static boolean isConnected() {
        return connected;
    }

    public static void start() {
        Thread t = new Thread(MediaBridge::run, "X Client media player bridge");
        t.setDaemon(true);
        t.start();
    }

    /** Queue a message for X Client; never blocks the render thread. */
    public static void send(JsonObject msg) {
        if (connected) outbox.offer(msg);
    }

    public static void send(String type) {
        JsonObject o = new JsonObject();
        o.addProperty("t", type);
        send(o);
    }

    private static Path bridgeFile() {
        String appData = System.getenv("APPDATA");
        Path base = appData != null ? Path.of(appData) : Path.of(System.getProperty("user.home"));
        return base.resolve(".xclient").resolve("video-bridge.json");
    }

    private static void run() {
        while (true) {
            try {
                Path file = bridgeFile();
                if (Files.isRegularFile(file)) {
                    JsonObject info = JsonParser.parseString(Files.readString(file)).getAsJsonObject();
                    session(info.get("port").getAsInt(), info.get("token").getAsString());
                }
            } catch (Exception ignored) {
                // X Client not running (or restarting); try again shortly.
            }
            try {
                Thread.sleep(2000);
            } catch (InterruptedException e) {
                return;
            }
        }
    }

    private static void session(int port, String token) throws IOException {
        try (Socket socket = new Socket()) {
            socket.connect(new InetSocketAddress("127.0.0.1", port), 1500);
            socket.setTcpNoDelay(true);
            socket.setReceiveBufferSize(4 << 20);
            DataInputStream in = new DataInputStream(new BufferedInputStream(socket.getInputStream(), 1 << 20));
            DataOutputStream out = new DataOutputStream(new BufferedOutputStream(socket.getOutputStream(), 1 << 14));

            outbox.clear();
            JsonObject hello = new JsonObject();
            hello.addProperty("t", "hello");
            hello.addProperty("token", token);
            writeJson(out, hello);
            out.flush();
            connected = true;
            MediaView.onConnected();

            Thread writer = new Thread(() -> writeLoop(out), "X Client media player bridge writer");
            writer.setDaemon(true);
            writer.start();
            try {
                readLoop(in);
            } finally {
                connected = false;
                outbox.clear();
                outbox.offer(POISON);
                MediaView.onDisconnected();
            }
        }
    }

    private static void writeLoop(DataOutputStream out) {
        try {
            while (true) {
                Object next = outbox.poll(5, TimeUnit.SECONDS);
                if (next == POISON) return;
                if (next instanceof JsonObject msg) writeJson(out, msg);
                // Batch whatever else is already queued into one flush.
                while ((next = outbox.poll()) instanceof JsonObject more) writeJson(out, more);
                if (next == POISON) return;
                out.flush();
            }
        } catch (IOException | InterruptedException ignored) {
            // Socket closed; the reader notices and reconnects.
        }
    }

    private static void writeJson(DataOutputStream out, JsonObject msg) throws IOException {
        byte[] bytes = msg.toString().getBytes(StandardCharsets.UTF_8);
        out.writeByte(TYPE_JSON);
        out.writeInt(bytes.length);
        out.write(bytes);
    }

    private static void readLoop(DataInputStream in) throws IOException {
        byte[] scratch = new byte[0];
        while (true) {
            int type = in.readUnsignedByte();
            int len = in.readInt();
            if (len < 0 || len > (64 << 20)) throw new IOException("bad frame length " + len);
            if (type == TYPE_FRAME) {
                int fullW = in.readUnsignedShort();
                int fullH = in.readUnsignedShort();
                int x = in.readUnsignedShort();
                int y = in.readUnsignedShort();
                int w = in.readUnsignedShort();
                int h = in.readUnsignedShort();
                int bytes = len - 12;
                if (scratch.length < bytes) scratch = new byte[bytes];
                in.readFully(scratch, 0, bytes);
                MediaFrames.apply(fullW, fullH, x, y, w, h, scratch);
            } else {
                byte[] bytes = new byte[len];
                in.readFully(bytes);
                if (type == TYPE_JSON) {
                    MediaView.onMessage(JsonParser.parseString(new String(bytes, StandardCharsets.UTF_8)).getAsJsonObject());
                }
            }
        }
    }
}
