package com.terraformersmc.modmenu.api;

/** Compile-only copy of Mod Menu's API (the real one ships with Mod Menu; excluded from our jar). */
public interface ModMenuApi {
   default ConfigScreenFactory<?> getModConfigScreenFactory() {
      return parent -> null;
   }
}
