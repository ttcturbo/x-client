package com.xclienthud;

import com.mojang.blaze3d.platform.InputConstants;

import java.util.HashMap;
import java.util.Locale;
import java.util.Map;

public final class MenuKeyCodes {
   public static final int UIO_SHIFT_RIGHT = 54;
   public static final int DEFAULT_UIO = 54;
   private static final Map<Integer, Integer> UIO_TO_GLFW = new HashMap<>();
   private static final Map<Integer, Integer> GLFW_TO_UIO = new HashMap<>();
   private static final Map<Integer, String> UIO_LABELS = new HashMap<>();

   private MenuKeyCodes() {
   }

   private static void map(int uio, int glfw, String label) {
      UIO_TO_GLFW.put(uio, glfw);
      GLFW_TO_UIO.put(glfw, uio);
      UIO_LABELS.put(uio, label);
   }

   public static int toGlfw(int uiohookKeycode) {
      Integer g = UIO_TO_GLFW.get(uiohookKeycode);
      return g != null ? g : InputConstants.KEY_RSHIFT;
   }

   public static int toUiohook(int glfwKey) {
      Integer u = GLFW_TO_UIO.get(glfwKey);
      return u != null ? u : 54;
   }

   public static boolean isKnownGlfw(int glfwKey) {
      return GLFW_TO_UIO.containsKey(glfwKey);
   }

   public static String label(int uiohookKeycode) {
      String s = UIO_LABELS.get(uiohookKeycode);
      return s != null ? s : "Key " + uiohookKeycode;
   }

   public static String labelFromGlfw(int glfwKey) {
      Integer u = GLFW_TO_UIO.get(glfwKey);
      return u != null ? label(u) : "Key " + glfwKey;
   }

   public static String shortFeatureTitle(String title) {
      return String.valueOf(title == null ? "" : title).replaceFirst("(?i)^Show\\s+", "").replaceFirst("(?i)\\s+HUD$", "").trim();
   }

   public static String upper(String s) {
      return s == null ? "" : s.toUpperCase(Locale.ROOT);
   }

   static {
      map(54, InputConstants.KEY_RSHIFT, "Right Shift");
      map(42, InputConstants.KEY_LSHIFT, "Left Shift");
      map(29, InputConstants.KEY_LCONTROL, "Left Ctrl");
      map(3613, InputConstants.KEY_RCONTROL, "Right Ctrl");
      map(56, InputConstants.KEY_LALT, "Left Alt");
      map(3640, InputConstants.KEY_RALT, "Right Alt");
      map(1, InputConstants.KEY_ESCAPE, "Escape");
      map(57, InputConstants.KEY_SPACE, "Space");
      map(28, InputConstants.KEY_RETURN, "Enter");
      map(14, InputConstants.KEY_BACKSPACE, "Backspace");
      map(15, InputConstants.KEY_TAB, "Tab");
      map(58, InputConstants.KEY_CAPSLOCK, "Caps Lock");
      map(12, InputConstants.KEY_MINUS, "Minus");
      map(13, InputConstants.KEY_EQUALS, "Equal");
      map(26, InputConstants.KEY_LBRACKET, "[");
      map(27, InputConstants.KEY_RBRACKET, "]");
      map(39, InputConstants.KEY_SEMICOLON, ";");
      map(40, InputConstants.KEY_APOSTROPHE, "'");
      map(51, InputConstants.KEY_COMMA, ",");
      map(52, InputConstants.KEY_PERIOD, ".");
      map(53, InputConstants.KEY_SLASH, "/");
      map(43, InputConstants.KEY_BACKSLASH, "\\");
      map(41, InputConstants.KEY_GRAVE, "`");
      map(2, InputConstants.KEY_1, "1");
      map(3, InputConstants.KEY_2, "2");
      map(4, InputConstants.KEY_3, "3");
      map(5, InputConstants.KEY_4, "4");
      map(6, InputConstants.KEY_5, "5");
      map(7, InputConstants.KEY_6, "6");
      map(8, InputConstants.KEY_7, "7");
      map(9, InputConstants.KEY_8, "8");
      map(10, InputConstants.KEY_9, "9");
      map(11, InputConstants.KEY_0, "0");
      map(30, InputConstants.KEY_A, "A");
      map(48, InputConstants.KEY_B, "B");
      map(46, InputConstants.KEY_C, "C");
      map(32, InputConstants.KEY_D, "D");
      map(18, InputConstants.KEY_E, "E");
      map(33, InputConstants.KEY_F, "F");
      map(34, InputConstants.KEY_G, "G");
      map(35, InputConstants.KEY_H, "H");
      map(23, InputConstants.KEY_I, "I");
      map(36, InputConstants.KEY_J, "J");
      map(37, InputConstants.KEY_K, "K");
      map(38, InputConstants.KEY_L, "L");
      map(50, InputConstants.KEY_M, "M");
      map(49, InputConstants.KEY_N, "N");
      map(24, InputConstants.KEY_O, "O");
      map(25, InputConstants.KEY_P, "P");
      map(16, InputConstants.KEY_Q, "Q");
      map(19, InputConstants.KEY_R, "R");
      map(31, InputConstants.KEY_S, "S");
      map(20, InputConstants.KEY_T, "T");
      map(22, InputConstants.KEY_U, "U");
      map(47, InputConstants.KEY_V, "V");
      map(17, InputConstants.KEY_W, "W");
      map(45, InputConstants.KEY_X, "X");
      map(21, InputConstants.KEY_Y, "Y");
      map(44, InputConstants.KEY_Z, "Z");
      map(59, InputConstants.KEY_F1, "F1");
      map(60, InputConstants.KEY_F2, "F2");
      map(61, InputConstants.KEY_F3, "F3");
      map(62, InputConstants.KEY_F4, "F4");
      map(63, InputConstants.KEY_F5, "F5");
      map(64, InputConstants.KEY_F6, "F6");
      map(65, InputConstants.KEY_F7, "F7");
      map(66, InputConstants.KEY_F8, "F8");
      map(67, InputConstants.KEY_F9, "F9");
      map(68, InputConstants.KEY_F10, "F10");
      map(87, InputConstants.KEY_F11, "F11");
      map(88, InputConstants.KEY_F12, "F12");
      map(3666, InputConstants.KEY_INSERT, "Insert");
      map(3655, InputConstants.KEY_HOME, "Home");
      map(3657, InputConstants.KEY_PAGEUP, "Page Up");
      map(3667, InputConstants.KEY_DELETE, "Delete");
      map(3663, InputConstants.KEY_END, "End");
      map(3665, InputConstants.KEY_PAGEDOWN, "Page Down");
      map(57416, InputConstants.KEY_UP, "Up");
      map(57419, InputConstants.KEY_LEFT, "Left");
      map(57421, InputConstants.KEY_RIGHT, "Right");
      map(57424, InputConstants.KEY_DOWN, "Down");
   }
}
