export function AboutView() {
  return (
    <div className="about-page">
      <header className="about-head">
        <h2>X Client</h2>
        <p>Launcher, HUD, skins and totems. Everything lives in %APPDATA%\.xclient.</p>
      </header>

      <section className="about-sec">
        <h3>What this is</h3>
        <p>
          X Client starts Minecraft for you. Play uses the profile you picked: version,
          Fabric/Forge/NeoForge, RAM, and whatever mods and packs you turned on. If launch dies, Logs
          is the first place to look.
        </p>
      </section>

      <section className="about-sec">
        <h3>Mods and packs</h3>
        <p>
          Browse Mods searches Modrinth. Click a card to see what it actually looks like before you
          install. My Mods and Resource Packs are per profile, so a clean instance and a stacked
          one can sit next to each other. Drop a .jar or .zip on those pages if you already have
          the file.
        </p>
      </section>

      <section className="about-sec">
        <h3>In game</h3>
        <p>
          Right Shift opens the HUD menu. FPS, armor, keystrokes, coords, clock, that stuff. Hit
          Adjust on a module and drag it. Scroll resizes. [ and ] fade the panel background. Esc
          saves. The HUD draws inside Minecraft, not as an overlay window on top.
        </p>
      </section>

      <section className="about-sec">
        <h3>Skins and totems</h3>
        <p>
          Skins is capes and the skin you want on this account. Totems is a custom undying texture
          plus a 3.42 second pop sound (the full vanilla totem clip). Long songs get clipped; pick
          the part you want.
        </p>
      </section>

      <section className="about-sec">
        <h3>Settings</h3>
        <p>
          Appearance only changes the launcher: scale and accent, plus a 24-hour clock if you want
          it. Java, RAM, profiles, recording, and Discord sit on the same page. Changing a jar
          mod still needs a game restart. HUD toggles do not.
        </p>
      </section>
    </div>
  );
}
