package com.tungsahur.render;

import com.mojang.blaze3d.vertex.PoseStack;
import com.mojang.blaze3d.vertex.VertexConsumer;

/** Additive glow shapes for the kill effect (drawn with the lightning render type: position + colour). */
public final class Glow {
   private Glow() {
   }

   /** Vertical 12-sided tube, bright at the bottom and fading to nothing at the top. */
   public static void prism(VertexConsumer vc, PoseStack.Pose pose, float r, float y0, float y1, int rgb, float a, float topA) {
      int n = 12;
      int bottom = withAlpha(rgb, a);
      int top = withAlpha(rgb, a * topA);
      for (int i = 0; i < n; i++) {
         double a0 = Math.PI * 2 * i / n;
         double a1 = Math.PI * 2 * (i + 1) / n;
         float x0 = (float)Math.cos(a0) * r;
         float z0 = (float)Math.sin(a0) * r;
         float x1 = (float)Math.cos(a1) * r;
         float z1 = (float)Math.sin(a1) * r;
         glowQuad(vc, pose, x0, y0, z0, bottom, x1, y0, z1, bottom, x1, y1, z1, top, x0, y1, z0, top);
      }
   }

   /** A ring of flickering flame tongues: a short vertical band, tilted so the rings read as a spiral. */
   public static void fireRing(VertexConsumer vc, PoseStack.Pose pose, float r, float y, float band, float spin, float a, float tilt) {
      int n = 28;
      for (int i = 0; i < n; i++) {
         double a0 = spin + Math.PI * 2 * i / n;
         double a1 = spin + Math.PI * 2 * (i + 1) / n;
         float y0 = y + (float)Math.sin(a0) * tilt * 0.5F;
         float y1 = y + (float)Math.sin(a1) * tilt * 0.5F;
         float flick0 = 0.7F + 0.3F * (float)Math.sin(a0 * 5.0 + spin * 3.0);
         float flick1 = 0.7F + 0.3F * (float)Math.sin(a1 * 5.0 + spin * 3.0);
         float x0 = (float)Math.cos(a0) * r;
         float z0 = (float)Math.sin(a0) * r;
         float x1 = (float)Math.cos(a1) * r;
         float z1 = (float)Math.sin(a1) * r;
         int c0 = withAlpha(0xFFFF8A10, a * flick0);
         int c1 = withAlpha(0xFFFF8A10, a * flick1);
         int t0 = withAlpha(0xFFFF4A00, 0.0F);
         // Core band, then a taller faint tongue above it.
         glowQuad(vc, pose, x0, y0, z0, c0, x1, y1, z1, c1, x1, y1 + band * flick1, z1, t0, x0, y0 + band * flick0, z0, t0);
         int w0 = withAlpha(0xFFFFF2C0, a * flick0 * 0.9F);
         int w1 = withAlpha(0xFFFFF2C0, a * flick1 * 0.9F);
         glowQuad(vc, pose, x0, y0 - 0.04F, z0, w0, x1, y1 - 0.04F, z1, w1, x1, y1, z1, c1, x0, y0, z0, c0);
         glowQuad(vc, pose, x0, y0 - 0.04F, z0, w0, x1, y1 - 0.04F, z1, w1, x1, y1 - 0.14F, z1, t0, x0, y0 - 0.14F, z0, t0);
      }
   }

   /** Flat glowing ring on the ground (soft inner and outer edges). */
   public static void annulus(VertexConsumer vc, PoseStack.Pose pose, float r, float w, float y, int rgb, float a) {
      int n = 40;
      int mid = withAlpha(rgb, a);
      int edge = withAlpha(rgb, 0.0F);
      float rin = Math.max(0.0F, r - w);
      float rout = r + w;
      for (int i = 0; i < n; i++) {
         double a0 = Math.PI * 2 * i / n;
         double a1 = Math.PI * 2 * (i + 1) / n;
         float c0 = (float)Math.cos(a0);
         float s0 = (float)Math.sin(a0);
         float c1 = (float)Math.cos(a1);
         float s1 = (float)Math.sin(a1);
         glowQuad(vc, pose, c0 * rin, y, s0 * rin, edge, c1 * rin, y, s1 * rin, edge, c1 * r, y, s1 * r, mid, c0 * r, y, s0 * r, mid);
         glowQuad(vc, pose, c0 * r, y, s0 * r, mid, c1 * r, y, s1 * r, mid, c1 * rout, y, s1 * rout, edge, c0 * rout, y, s0 * rout, edge);
      }
   }

   /** A few sparks drifting up out of the ring (two crossed quads each, so they show from any side). */
   public static void embers(VertexConsumer vc, PoseStack.Pose pose, float time, float h, float a) {
      for (int i = 0; i < 18; i++) {
         float seed = i * 12.9898F;
         float life = (time * (0.6F + (i % 5) * 0.08F) + fract(seed)) % 1.0F;
         double ang = fract(seed * 1.7F) * Math.PI * 2 + time * 0.8;
         float rad = 0.3F + fract(seed * 2.3F) * 1.0F;
         float x = (float)Math.cos(ang) * rad;
         float z = (float)Math.sin(ang) * rad;
         float y = life * (h + 1.5F);
         float s = 0.05F;
         int c = withAlpha(0xFFFFC85A, a * (1.0F - life));
         glowQuad(vc, pose, x - s, y - s, z, c, x + s, y - s, z, c, x + s, y + s, z, c, x - s, y + s, z, c);
         glowQuad(vc, pose, x, y - s, z - s, c, x, y - s, z + s, c, x, y + s, z + s, c, x, y + s, z - s, c);
      }
   }

   /** Additive quad, emitted in both windings so it shows from both sides. */
   public static void glowQuad(
      VertexConsumer vc, PoseStack.Pose pose,
      float x0, float y0, float z0, int c0, float x1, float y1, float z1, int c1,
      float x2, float y2, float z2, int c2, float x3, float y3, float z3, int c3
   ) {
      vc.addVertex(pose, x0, y0, z0).setColor(c0);
      vc.addVertex(pose, x1, y1, z1).setColor(c1);
      vc.addVertex(pose, x2, y2, z2).setColor(c2);
      vc.addVertex(pose, x3, y3, z3).setColor(c3);
      vc.addVertex(pose, x3, y3, z3).setColor(c3);
      vc.addVertex(pose, x2, y2, z2).setColor(c2);
      vc.addVertex(pose, x1, y1, z1).setColor(c1);
      vc.addVertex(pose, x0, y0, z0).setColor(c0);
   }

   public static int withAlpha(int argb, float a) {
      int alpha = Math.round(Math.max(0.0F, Math.min(1.0F, a)) * 255.0F);
      return alpha << 24 | argb & 0xFFFFFF;
   }

   private static float fract(float v) {
      return v - (float)Math.floor(v);
   }
}
