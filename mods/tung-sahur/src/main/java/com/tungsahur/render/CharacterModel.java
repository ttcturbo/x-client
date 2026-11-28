package com.tungsahur.render;

import com.mojang.blaze3d.vertex.PoseStack;
import com.mojang.blaze3d.vertex.VertexConsumer;
import java.io.DataInputStream;
import java.io.IOException;
import java.io.InputStream;
import java.nio.charset.StandardCharsets;
import java.util.LinkedHashMap;
import java.util.Map;
import net.minecraft.resources.Identifier;
import org.joml.Matrix3f;
import org.joml.Matrix4f;
import org.joml.Vector3f;

/**
 * A character mesh converted in Blender (tools/blender/import_models.py) and stored as .tsm: named parts, each a list of
 * textured triangles plus the point it pivots around. Units are blocks, feet at the origin, facing +Z.
 */
public final class CharacterModel {
   public final String name;
   public final Identifier texture;
   private final Map<String, Part> parts = new LinkedHashMap<>();

   private CharacterModel(String name, Identifier texture) {
      this.name = name;
      this.texture = texture;
   }

   static final class Part {
      final float px;
      final float py;
      final float pz;
      /** x, y, z, u, v per vertex, three vertices per triangle. */
      final float[] data;
      /** nx, ny, nz per vertex. */
      final float[] normals;
      final int vertices;
      /** Bounds relative to the pivot, x y z. */
      final float[] min = {Float.MAX_VALUE, Float.MAX_VALUE, Float.MAX_VALUE};
      final float[] max = {-Float.MAX_VALUE, -Float.MAX_VALUE, -Float.MAX_VALUE};
      /** Centre of the part's lowest end (the hand, for an arm), relative to the pivot. */
      final float[] end = new float[3];

      Part(float px, float py, float pz, float[] data, float[] normals, int vertices) {
         this.px = px;
         this.py = py;
         this.pz = pz;
         this.data = data;
         this.normals = normals;
         this.vertices = vertices;
         for (int i = 0; i < vertices; i++) {
            for (int a = 0; a < 3; a++) {
               float c = data[i * 5 + a] - (a == 0 ? px : a == 1 ? py : pz);
               this.min[a] = Math.min(this.min[a], c);
               this.max[a] = Math.max(this.max[a], c);
            }
         }

         // The hand: the lowest 0.12 blocks of the part.
         float n = 0.0F;
         for (int i = 0; i < vertices; i++) {
            if (data[i * 5 + 1] - py < this.min[1] + 0.12F) {
               for (int a = 0; a < 3; a++) {
                  this.end[a] += data[i * 5 + a] - (a == 0 ? px : a == 1 ? py : pz);
               }

               n++;
            }
         }

         for (int a = 0; a < 3; a++) {
            this.end[a] = n > 0.0F ? this.end[a] / n : 0.0F;
         }
      }
   }

   public static CharacterModel load(String name) {
      Identifier texture = Identifier.fromNamespaceAndPath("tungsahur", "textures/entity/" + name + ".png");
      CharacterModel model = new CharacterModel(name, texture);
      String path = "/assets/tungsahur/models/" + name + ".tsm";
      try (InputStream raw = CharacterModel.class.getResourceAsStream(path)) {
         if (raw == null) {
            throw new IOException("missing " + path);
         }

         DataInputStream in = new DataInputStream(new java.io.BufferedInputStream(raw, 1 << 16));
         byte[] magic = new byte[4];
         in.readFully(magic);
         if (!"TSM1".equals(new String(magic, StandardCharsets.US_ASCII))) {
            throw new IOException("bad header in " + path);
         }

         int partCount = in.readInt();
         for (int p = 0; p < partCount; p++) {
            byte[] nameBytes = new byte[in.readShort()];
            in.readFully(nameBytes);
            float px = in.readFloat();
            float py = in.readFloat();
            float pz = in.readFloat();
            int count = in.readInt();
            float[] data = new float[count * 5];
            float[] normals = new float[count * 3];
            for (int i = 0; i < count; i++) {
               data[i * 5] = in.readFloat();
               data[i * 5 + 1] = in.readFloat();
               data[i * 5 + 2] = in.readFloat();
               data[i * 5 + 3] = in.readFloat();
               data[i * 5 + 4] = in.readFloat();
               normals[i * 3] = in.readByte() / 127.0F;
               normals[i * 3 + 1] = in.readByte() / 127.0F;
               normals[i * 3 + 2] = in.readByte() / 127.0F;
               in.readByte();
            }

            model.parts.put(new String(nameBytes, StandardCharsets.UTF_8), new Part(px, py, pz, data, normals, count));
         }
      } catch (IOException e) {
         throw new RuntimeException("Tung Tung Sahur: couldn't load model " + name, e);
      }

      return model;
   }

   /**
    * Draws the model. The pose stack is already at the feet, rotated so +Z is forward and scaled.
    * Rotations are radians (X then Z) around each part's pivot; jaw opens 0..1.
    */
   public void draw(VertexConsumer vc, PoseStack.Pose pose, Pose p, int light, int overlay, int argb) {
      for (Map.Entry<String, Part> e : this.parts.entrySet()) {
         Part part = e.getValue();
         Matrix4f m = new Matrix4f();
         switch (e.getKey()) {
            case "arm_r", "bat" -> rotate(m, this.parts.getOrDefault("arm_r", part), p.armRX, p.armRZ);
            case "arm_l" -> rotate(m, part, p.armLX, p.armLZ);
            case "leg_r" -> rotate(m, part, p.legRX, 0.0F);
            case "leg_l" -> rotate(m, part, p.legLX, 0.0F);
            case "jaw" -> m.translate(part.px, part.py, part.pz).rotateX(p.jaw * 0.3F).translate(-part.px, -part.py, -part.pz);
            default -> {
            }
         }

         emit(vc, pose, part, m, light, overlay, argb);
      }
   }

   public java.util.Set<String> partNames() {
      return this.parts.keySet();
   }

   /** A part's pivot in model units (blocks, feet at the origin, Y up, facing +Z), or null if there is no such part. */
   public Vector3f pivot(String name) {
      Part part = this.parts.get(name);
      return part == null ? null : new Vector3f(part.px, part.py, part.pz);
   }

   /** A part's bounds relative to its pivot as {minX, minY, minZ, maxX, maxY, maxZ}, or null. */
   public float[] bounds(String name) {
      Part part = this.parts.get(name);
      return part == null ? null : new float[]{part.min[0], part.min[1], part.min[2], part.max[0], part.max[1], part.max[2]};
   }

   /** Centre of a part's lowest end (an arm's hand) relative to its pivot, or null. */
   public Vector3f end(String name) {
      Part part = this.parts.get(name);
      return part == null ? null : new Vector3f(part.end[0], part.end[1], part.end[2]);
   }

   /** Draws every part with its own matrix (parts without one are skipped). */
   public void draw(VertexConsumer vc, PoseStack.Pose pose, Map<String, Matrix4f> matrices, int light, int overlay, int argb) {
      for (Map.Entry<String, Part> e : this.parts.entrySet()) {
         Matrix4f m = matrices.get(e.getKey());
         if (m != null) {
            emit(vc, pose, e.getValue(), m, light, overlay, argb);
         }
      }
   }

   /** Draws one part with its pivot moved to the origin (used for the first-person arm). False if the part is missing. */
   public boolean drawPart(VertexConsumer vc, PoseStack.Pose pose, String name, int light, int overlay, int argb) {
      Part part = this.parts.get(name);
      if (part == null) {
         return false;
      }

      emit(vc, pose, part, new Matrix4f().translation(-part.px, -part.py, -part.pz), light, overlay, argb);
      return true;
   }

   private static void rotate(Matrix4f m, Part part, float rx, float rz) {
      if (rx == 0.0F && rz == 0.0F) {
         return;
      }

      m.translate(part.px, part.py, part.pz).rotateX(rx).rotateZ(rz).translate(-part.px, -part.py, -part.pz);
   }

   private static void emit(VertexConsumer vc, PoseStack.Pose pose, Part part, Matrix4f m, int light, int overlay, int argb) {
      Matrix3f nm = new Matrix3f();
      m.get3x3(nm);
      Vector3f pos = new Vector3f();
      Vector3f nor = new Vector3f();
      float[] d = part.data;
      float[] n = part.normals;
      for (int i = 0; i < part.vertices; i += 3) {
         // The entity render types draw quads, so each triangle repeats its last corner.
         for (int k = 0; k < 4; k++) {
            int v = i + Math.min(k, 2);
            m.transformPosition(d[v * 5], d[v * 5 + 1], d[v * 5 + 2], pos);
            nm.transform(n[v * 3], n[v * 3 + 1], n[v * 3 + 2], nor);
            vc.addVertex(pose, pos.x, pos.y, pos.z)
               .setColor(argb)
               .setUv(d[v * 5 + 3], d[v * 5 + 4])
               .setOverlay(overlay)
               .setLight(light)
               .setNormal(pose, nor.x, nor.y, nor.z);
         }
      }
   }

   /** Per-frame animation values for the moving parts. */
   public static final class Pose {
      public float armRX;
      public float armRZ;
      public float armLX;
      public float armLZ;
      public float legRX;
      public float legLX;
      /** Mouth opening, 0..1 (the jaw hinges down). */
      public float jaw;

      public Pose reset() {
         this.armRX = this.armRZ = this.armLX = this.armLZ = this.legRX = this.legLX = this.jaw = 0.0F;
         return this;
      }
   }
}
