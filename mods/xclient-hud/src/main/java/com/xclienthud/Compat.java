package com.xclienthud;

import com.mojang.blaze3d.platform.InputConstants;
import java.io.File;
import java.lang.reflect.Constructor;
import java.lang.reflect.Method;
import java.nio.file.Path;
import java.util.Locale;
import net.minecraft.client.Minecraft;
import net.minecraft.client.Options;
import net.minecraft.client.gui.screens.Screen;

/**
 * Calls whose shape differs between Minecraft 26.2 and 26.3, resolved at runtime so the
 * same source compiles and runs on both.
 */
public final class Compat {
   private static InputConstants.Type keyboard;

   private Compat() {
   }

   /** The keyboard key type: KEYSYM in 26.2, KEYBOARD in 26.3. */
   public static InputConstants.Type keyboard() {
      if (keyboard == null) {
         for (String name : new String[]{"KEYBOARD", "KEYSYM"}) {
            try {
               keyboard = InputConstants.Type.valueOf(name);
               break;
            } catch (IllegalArgumentException ignored) {
            }
         }
         if (keyboard == null) {
            keyboard = InputConstants.Type.values()[0];
         }
      }
      return keyboard;
   }

   private static Object textInput;
   private static Method textStart;
   private static Method textStop;
   private static boolean textLooked;

   /**
    * 26.3 (SDL) only delivers typed characters while text input is started; vanilla does it for focused
    * EditBoxes and sign editing. Screens that read charTyped themselves must ask for it. No-op on 26.2.
    */
   public static void textInput(Minecraft mc, Object owner, boolean on) {
      try {
         if (!textLooked) {
            textLooked = true;
            Method getter = Minecraft.class.getMethod("textInputManager");
            textInput = getter.invoke(mc);
            textStart = textInput.getClass().getMethod("startTextInput", Object.class);
            textStop = textInput.getClass().getMethod("stopTextInput", Object.class);
         }
         if (textInput != null) {
            (on ? textStart : textStop).invoke(textInput, owner);
         }
      } catch (Throwable t) {
         textInput = null;
      }
   }

   private static Method keyDown;
   private static boolean keyDownTakesWindow;

   /**
    * Whether a keyboard key (an InputConstants KEY_ code for this version) is held. 26.2 asks the window
    * (GLFW); 26.3 dropped GLFW for SDL and asks InputConstants directly.
    */
   public static boolean isKeyDown(Minecraft mc, int key) {
      try {
         if (keyDown == null) {
            for (Method m : InputConstants.class.getMethods()) {
               if (!m.getName().equals("isKeyDown") || m.getReturnType() != boolean.class) {
                  continue;
               }
               Class<?>[] p = m.getParameterTypes();
               if (p.length == 1 && p[0] == int.class) {
                  keyDown = m;
                  keyDownTakesWindow = false;
                  break;
               }
               if (p.length == 2 && p[1] == int.class) {
                  keyDown = m;
                  keyDownTakesWindow = true;
               }
            }
         }
         if (keyDown == null) {
            return false;
         }
         Object r = keyDownTakesWindow ? keyDown.invoke(null, mc.getWindow(), key) : keyDown.invoke(null, key);
         return Boolean.TRUE.equals(r);
      } catch (Throwable t) {
         return false;
      }
   }

   /** Open a folder or file in the system file browser / default app. */
   public static void open(Path target) {
      if (target == null) {
         return;
      }
      try {
         Object os = Class.forName("net.minecraft.util.Util").getMethod("getPlatform").invoke(null);
         for (Method m : os.getClass().getMethods()) {
            if ((m.getName().equals("openPath") || m.getName().equals("openFile")) && m.getParameterCount() == 1) {
               Class<?> p = m.getParameterTypes()[0];
               if (p == Path.class) {
                  m.invoke(os, target);
                  return;
               }
               if (p == File.class) {
                  m.invoke(os, target.toFile());
                  return;
               }
            }
         }
      } catch (Throwable ignored) {
      }
      try {
         String osName = System.getProperty("os.name", "").toLowerCase(Locale.ROOT);
         String abs = target.toAbsolutePath().toString();
         ProcessBuilder pb = osName.contains("win")
            ? new ProcessBuilder("explorer.exe", abs)
            : osName.contains("mac") ? new ProcessBuilder("open", abs) : new ProcessBuilder("xdg-open", abs);
         pb.start();
      } catch (Throwable ignored) {
      }
   }

   /** The vanilla Options screen (26.2 took an extra "from pause menu" flag). */
   public static Screen optionsScreen(Screen parent, Options options) {
      try {
         Class<?> cls = Class.forName("net.minecraft.client.gui.screens.options.OptionsScreen");
         for (Constructor<?> c : cls.getConstructors()) {
            Class<?>[] p = c.getParameterTypes();
            if (p.length == 2 && p[0] == Screen.class && p[1] == Options.class) {
               return (Screen)c.newInstance(parent, options);
            }
            if (p.length == 3 && p[0] == Screen.class && p[1] == Options.class && p[2] == boolean.class) {
               return (Screen)c.newInstance(parent, options, true);
            }
         }
      } catch (Throwable ignored) {
      }
      return null;
   }

   /** Open-to-LAN screen: MultiplayerOptionsScreen in 26.2, WorldOptionsScreen in 26.3. */
   public static Screen lanScreen(Screen parent) {
      Minecraft mc = Minecraft.getInstance();
      try {
         Class<?> cls = Class.forName("net.minecraft.client.gui.screens.MultiplayerOptionsScreen");
         return (Screen)cls.getConstructor(Screen.class).newInstance(parent);
      } catch (Throwable ignored) {
      }
      try {
         Class<?> cls = Class.forName("net.minecraft.client.gui.screens.WorldOptionsScreen");
         for (Constructor<?> c : cls.getConstructors()) {
            Class<?>[] p = c.getParameterTypes();
            if (p.length == 2 && p[0] == Screen.class && mc != null && mc.level != null && p[1].isInstance(mc.level)) {
               return (Screen)c.newInstance(parent, mc.level);
            }
         }
      } catch (Throwable ignored) {
      }
      return null;
   }
}
