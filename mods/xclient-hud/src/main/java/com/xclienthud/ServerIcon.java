package com.xclienthud;

import com.mojang.blaze3d.platform.NativeImage;
import java.io.ByteArrayInputStream;
import java.util.Arrays;
import net.minecraft.client.Minecraft;
import net.minecraft.client.gui.screens.FaviconTexture;
import net.minecraft.client.multiplayer.ServerData;
import net.minecraft.resources.Identifier;

/**
 * The current server's icon (the one in the server list), as a texture for the Server Address
 * HUD. The server sends it when you join, so it works for direct connects too.
 */
public final class ServerIcon {
   private static FaviconTexture texture;
   private static String textureIp;
   private static byte[] uploaded;

   private ServerIcon() {
   }

   /** Texture for the server you're on, or null in singleplayer / when it has no icon. */
   public static Identifier current(Minecraft mc) {
      if (mc == null || mc.isLocalServer()) {
         return null;
      }

      ServerData data = mc.getCurrentServer();
      byte[] bytes = data == null ? null : data.getIconBytes();
      if (bytes == null || bytes.length == 0) {
         return null;
      }

      try {
         if (texture == null || texture.isClosed() || !data.ip.equals(textureIp)) {
            if (texture != null && !texture.isClosed()) {
               texture.close();
            }

            texture = FaviconTexture.forServer(mc.getTextureManager(), data.ip);
            textureIp = data.ip;
            uploaded = null;
         }

         if (uploaded == null || !Arrays.equals(uploaded, bytes)) {
            texture.upload(NativeImage.read(new ByteArrayInputStream(bytes)));
            uploaded = bytes;
         }

         return texture.textureLocation();
      } catch (Throwable ignored) {
         return null;
      }
   }
}
