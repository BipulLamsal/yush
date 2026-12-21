#!/usr/bin/env bash
# Prepares both benchmark arms once. Run from the repo root or bench/.
#   - builds the yush binary (release)
#   - fetches the official Remotion agent skills at a pinned commit
#   - creates a blank Remotion project with dependencies and the headless
#     browser installed, so neither arm spends tokens or time on installs
set -euo pipefail
cd "$(dirname "$0")"
CACHE=.cache
REMOTION_SKILLS_COMMIT=5aa7ec5dea3e3f8dcb97345393b05a4f43648e1a
REMOTION_VERSION=4.0.550
mkdir -p "$CACHE"

(cd .. && cargo build --release -q -p yush-cli)

if [ ! -d "$CACHE/remotion-skills" ]; then
  git clone -q https://github.com/remotion-dev/skills "$CACHE/remotion-skills"
fi
git -C "$CACHE/remotion-skills" fetch -q origin "$REMOTION_SKILLS_COMMIT" 2>/dev/null || true
git -C "$CACHE/remotion-skills" checkout -q "$REMOTION_SKILLS_COMMIT"

T="$CACHE/remotion-template"
if [ ! -d "$T/node_modules" ]; then
  mkdir -p "$T/src"
  cat > "$T/package.json" <<JSON
{
  "name": "video",
  "private": true,
  "scripts": { "studio": "remotion studio", "render": "remotion render" },
  "dependencies": {
    "@remotion/cli": "$REMOTION_VERSION",
    "remotion": "$REMOTION_VERSION",
    "react": "19.2.0",
    "react-dom": "19.2.0"
  },
  "devDependencies": { "typescript": "5.9.3", "@types/react": "19.2.2" }
}
JSON
  cat > "$T/tsconfig.json" <<'JSON'
{ "compilerOptions": { "target": "ES2022", "module": "ES2022", "moduleResolution": "bundler", "jsx": "react-jsx", "strict": true, "skipLibCheck": true, "noEmit": true }, "include": ["src"] }
JSON
  cat > "$T/remotion.config.ts" <<'TS'
import { Config } from "@remotion/cli/config";
Config.setVideoImageFormat("jpeg");
TS
  cat > "$T/src/index.ts" <<'TS'
import { registerRoot } from "remotion";
import { RemotionRoot } from "./Root";
registerRoot(RemotionRoot);
TS
  cat > "$T/src/Root.tsx" <<'TS'
import { Composition } from "remotion";
import { Main } from "./Main";
export const RemotionRoot: React.FC = () => (
  <Composition id="Main" component={Main} durationInFrames={150} fps={30} width={1080} height={1920} />
);
TS
  cat > "$T/src/Main.tsx" <<'TS'
import { AbsoluteFill } from "remotion";
export const Main: React.FC = () => <AbsoluteFill style={{ backgroundColor: "white" }} />;
TS
  (cd "$T" && npm install --silent --no-audit --no-fund && npx remotion browser ensure)
fi
echo "setup done: yush $(../target/release/yush --help >/dev/null && echo ok), remotion skills $REMOTION_SKILLS_COMMIT, template $T"
