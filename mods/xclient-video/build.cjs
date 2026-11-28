/**
 * Builds the X Client Video Fabric mod for Minecraft 1.21.11 and copies it into electron/assets/mods.
 *
 * 1.21.11 is obfuscated, so unlike the 26.x mods this one needs Gradle + Fabric Loom (Mojang
 * mappings). Uses Gradle from XCLIENT_GRADLE, else %LOCALAPPDATA%/xclient-build/gradle-9.2.1
 * (downloaded on first run), and the Java runtime X Client already downloaded for Minecraft.
 *
 *   node mods/xclient-video/build.cjs
 */
const fs = require('fs');
const path = require('path');
const os = require('os');
const { execFileSync } = require('child_process');

const GRADLE_VERSION = '9.2.1';
const root = __dirname;
const appData = process.env.APPDATA || path.join(os.homedir(), 'AppData', 'Roaming');
const gameDir = path.join(appData, '.xclient');
const toolsDir = path.join(process.env.LOCALAPPDATA || os.tmpdir(), 'xclient-build');
const isWin = process.platform === 'win32';

function findJavaHome() {
  if (process.env.JAVA_HOME && fs.existsSync(process.env.JAVA_HOME)) return process.env.JAVA_HOME;
  const stack = [path.join(gameDir, 'runtime')];
  while (stack.length) {
    const dir = stack.pop();
    let entries = [];
    try { entries = fs.readdirSync(dir, { withFileTypes: true }); } catch { continue; }
    for (const e of entries) {
      const full = path.join(dir, e.name);
      if (e.isDirectory()) stack.push(full);
      else if (/^javac(\.exe)?$/.test(e.name)) return path.dirname(dir);
    }
  }
  throw new Error('No JDK found; set JAVA_HOME or launch Minecraft once from X Client to download Java.');
}

function gradleBin() {
  const home = process.env.XCLIENT_GRADLE || path.join(toolsDir, `gradle-${GRADLE_VERSION}`);
  const bin = path.join(home, 'bin', isWin ? 'gradle.bat' : 'gradle');
  if (fs.existsSync(bin)) return bin;
  fs.mkdirSync(toolsDir, { recursive: true });
  const zip = path.join(toolsDir, `gradle-${GRADLE_VERSION}-bin.zip`);
  console.log(`Downloading Gradle ${GRADLE_VERSION}…`);
  execFileSync('curl', ['-sSfL', '-o', zip, `https://services.gradle.org/distributions/gradle-${GRADLE_VERSION}-bin.zip`], { stdio: 'inherit' });
  new (require('adm-zip'))(zip).extractAllTo(toolsDir, true);
  return bin;
}

const env = { ...process.env, JAVA_HOME: findJavaHome() };
const gradle = gradleBin();
execFileSync(gradle, ['build', '--no-daemon', '-q'], { cwd: root, env, stdio: 'inherit', shell: isWin });

const libs = path.join(root, 'build', 'libs');
const jar = fs.readdirSync(libs).find((n) => /^xclient-video-[\d.]+\.jar$/.test(n));
if (!jar) throw new Error(`No jar in ${libs}`);
const destDir = path.join(root, '..', '..', 'electron', 'assets', 'mods');
for (const n of fs.readdirSync(destDir)) {
  if (/^xclient-video-.*\.jar$/.test(n)) fs.unlinkSync(path.join(destDir, n));
}
fs.copyFileSync(path.join(libs, jar), path.join(destDir, jar));
console.log(`Built ${path.relative(process.cwd(), path.join(destDir, jar))}`);
