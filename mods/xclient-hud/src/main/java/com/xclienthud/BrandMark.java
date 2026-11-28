package com.xclienthud;

import net.minecraft.network.chat.Component;
import net.minecraft.network.chat.MutableComponent;
import net.minecraft.network.chat.Style;

public final class BrandMark {
   public static final String GLYPH = "\ue000";

   private BrandMark() {
   }

   public static boolean alreadyPrefixed(Component text) {
      if (text == null) {
         return false;
      }

      String s = text.getString();
      return s != null && s.startsWith("\ue000");
   }

   public static Component prefix(Component name) {
      if (name != null && !alreadyPrefixed(name)) {
         MutableComponent mark = Component.literal("\ue000 ").setStyle(Style.EMPTY.withItalic(Boolean.FALSE).withBold(Boolean.FALSE));
         return Component.empty().append(mark).append(name);
      } else {
         return name;
      }
   }
}
