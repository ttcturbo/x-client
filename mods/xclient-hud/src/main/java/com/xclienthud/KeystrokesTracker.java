package com.xclienthud;

import com.mojang.blaze3d.platform.InputConstants;

import java.util.ArrayDeque;
import java.util.Deque;
import net.minecraft.client.KeyMapping;
import net.minecraft.client.Minecraft;
import net.minecraft.client.Options;

public final class KeystrokesTracker {
   private static final long CPS_WINDOW_MS = 1000L;
   private static final Deque<Long> leftClicks = new ArrayDeque<>();
   private static final Deque<Long> rightClicks = new ArrayDeque<>();
   private static boolean prevAttack;
   private static boolean prevUse;

   private KeystrokesTracker() {
   }

   public static void tick(Minecraft mc) {
      if (mc != null && mc.options != null) {
         Options opts = mc.options;
         boolean attack = opts.keyAttack.isDown();
         boolean use = opts.keyUse.isDown();
         long now = System.currentTimeMillis();
         // Clicks are counted from mouse events (MouseHandlerMixin); keys bound to attack/use
         // on the keyboard still count here, once per press.
         if (attack && !prevAttack && !mouseBound(opts.keyAttack)) {
            leftClicks.addLast(now);
         }

         if (use && !prevUse && !mouseBound(opts.keyUse)) {
            rightClicks.addLast(now);
         }

         prevAttack = attack;
         prevUse = use;
         prune(leftClicks, now);
         prune(rightClicks, now);
      }
   }

   /** A real mouse press (GLFW button 0 = left, 1 = right), only while playing. */
   public static void onMousePress(int button) {
      Minecraft mc = Minecraft.getInstance();
      if (mc == null || mc.gui.screen() != null || mc.player == null || mc.options == null) {
         return;
      }

      long now = System.currentTimeMillis();
      if (isButton(mc.options.keyAttack, button)) {
         leftClicks.addLast(now);
      } else if (isButton(mc.options.keyUse, button)) {
         rightClicks.addLast(now);
      }
   }

   private static boolean mouseBound(KeyMapping key) {
      try {
         return key.saveString().startsWith("key.mouse.");
      } catch (Throwable ignored) {
         return false;
      }
   }

   private static boolean isButton(KeyMapping key, int button) {
      try {
         return key.saveString().equals("key.mouse." + (button == InputConstants.MOUSE_BUTTON_LEFT ? "left" : button == InputConstants.MOUSE_BUTTON_RIGHT ? "right" : button == InputConstants.MOUSE_BUTTON_MIDDLE ? "middle" : String.valueOf(button + 1)));
      } catch (Throwable ignored) {
         return false;
      }
   }

   public static boolean w(Minecraft mc) {
      return down(mc, mc != null && mc.options != null ? mc.options.keyUp : null);
   }

   public static boolean a(Minecraft mc) {
      return down(mc, mc != null && mc.options != null ? mc.options.keyLeft : null);
   }

   public static boolean s(Minecraft mc) {
      return down(mc, mc != null && mc.options != null ? mc.options.keyDown : null);
   }

   public static boolean d(Minecraft mc) {
      return down(mc, mc != null && mc.options != null ? mc.options.keyRight : null);
   }

   public static boolean lmb(Minecraft mc) {
      return down(mc, mc != null && mc.options != null ? mc.options.keyAttack : null);
   }

   public static boolean rmb(Minecraft mc) {
      return down(mc, mc != null && mc.options != null ? mc.options.keyUse : null);
   }

   public static int leftCps() {
      prune(leftClicks, System.currentTimeMillis());
      return leftClicks.size();
   }

   public static int rightCps() {
      prune(rightClicks, System.currentTimeMillis());
      return rightClicks.size();
   }

   private static boolean down(Minecraft mc, KeyMapping key) {
      return mc != null && key != null && key.isDown();
   }

   private static void prune(Deque<Long> clicks, long now) {
      while (!clicks.isEmpty() && now - clicks.peekFirst() > 1000L) {
         clicks.removeFirst();
      }
   }
}
