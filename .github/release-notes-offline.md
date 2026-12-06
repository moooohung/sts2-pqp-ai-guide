# pqp AI Guide (Offline) {{VERSION}}

**pqp AI Guide (Offline)** (mod ID `PqpAiGuideOffline`) is the standalone offline edition of the *Slay the Spire 2* AI guide mod. It is released exclusively here on GitHub Releases and is never published on the Steam Workshop.

## What's New in This Release (*Slay the Spire 2* v0.114.0)

- Added support for Dread mode in game version 0.114.0: both AI recommendation percentages and multiplayer AI teammates (pqp AI) now work in Dread runs.
- The bundled AI model (checkpoint 42100) has not yet been trained on Dread runs, so recommendations in Dread may be weaker than in Standard mode; a Dread-trained model will be distributed separately later.
- Dread runs are neither recorded nor uploaded (regardless of Save Replays settings), are not saved as replays, and are not used for AI training. Standard mode behavior, recording, and replays remain unchanged.
- The mod now loads on any game build (verified build: 0.114.0). On unverified builds, it checks features at startup, disables only unsupported parts, shows a once-per-build "Build not yet verified" notice on the main menu, still computes screen-based AI recommendations, and marks recordings as "Unverified" (excluded from AI training until verified).

## What It Does

- **In-game AI recommendations:** Shows pqp AI recommendation percentages (`%`) on cards, relics, potions, events, rest sites, shops, map paths, and combat choices.
- **Multiplayer AI teammates:** Lets the host add pqp AI teammates in multiplayer lobbies.
- **Play by Original Rules (`원본 규칙으로 플레이`):** Lets standard solo and multiplayer runs use original game content pools and suspend game-logic patches from other mods without restarting, controlled via the Settings toggle.
- **Bundled, fixed AI model:** Includes a fixed AI policy checkpoint in `PqpAiGuideOffline/policy/` verified by SHA-256.

## What It Does Not Do

- **Never connects to the internet:** Contains no networking code and makes no network requests.
- **No recording or uploads:** Does not record runs, upload replays, or send training data.
- **No online UI or prompts:** Has no first-launch data-sharing consent popup, no in-game **My Replays** or **Local Storage** menu, no automatic model updates, and no external websites.

## Installation & Requirements

1. Download `{{ZIP}}` from this release and unzip it into `<game>\mods\` (your *Slay the Spire 2* folder's `mods` directory, creating `<game>\mods\PqpAiGuideOffline\`).
2. **Use only one of the two editions:** Do not enable this mod together with [the online edition](https://steamcommunity.com/sharedfiles/filedetails/?id=3829382996) (**pqp AI Guide & Replay**). If the online edition is enabled, the offline edition automatically stands down and does nothing.

## Licenses

- **Source code (`AGPL-3.0-or-later`):** The mod's source code at https://github.com/moooohung/sts2-pqp-ai-guide is licensed under `AGPL-3.0-or-later` (see `LICENSE` and `LICENSE-EXCEPTION.md`).
- **Bundled AI model weights (`PqpAiGuideOffline/policy/MODEL-LICENSE.md`):** The AGPL-3.0 code license does not cover the model weights. Under `PqpAiGuideOffline/policy/MODEL-LICENSE.md`, the bundled weights are licensed solely for use inside this mod; extracting, modifying, redistributing separately, or training/distilling from them is prohibited.

*Not affiliated with Mega Crit.*

## Build & Checksums

- **Version:** `{{VERSION}}`
- **Archive:** `{{ZIP}}`
- **Archive SHA-256:** `{{ZIP_SHA256}}`
- **Bundled Model Checkpoint:** `{{CHECKPOINT_ID}}`
- **Model Weights SHA-256:** `{{WEIGHTS_SHA256}}`
- **Source Commit:** `{{SOURCE_COMMIT}}`

---

# 피큐피 AI 가이드 (오프라인) {{VERSION}} 안내

**피큐피 AI 가이드 (오프라인)** (`pqp AI Guide (Offline)`, 모드 ID `PqpAiGuideOffline`)은 *Slay the Spire 2*용 AI 가이드 모드의 오프라인 전용 에디션입니다. Steam 창작마당에는 출시되지 않으며, 오직 GitHub Releases를 통해서만 배포됩니다.

## 이번 릴리스 변경사항 (*Slay the Spire 2* v0.114.0)

- 게임 0.114.0의 Dread(드레드) 모드를 지원합니다. Dread 런에서도 AI 추천 확률 표시와 멀티플레이 AI 동료(pqp AI)가 작동합니다.
- 동봉된 AI 모델(체크포인트 42100)은 아직 Dread 런으로 학습하지 않아 Dread에서는 일반 모드보다 추천이 약할 수 있으며, Dread 학습 모델은 추후 별도 배포합니다.
- Dread 런은 기록·업로드하지 않으며(리플레이 저장 설정 무관), 리플레이로 남거나 AI 학습에 쓰이지 않습니다. 일반 모드의 동작·기록·리플레이는 기존과 동일합니다.
- 모드는 모든 게임 빌드에서 켜집니다(확인된 빌드: 0.114.0). 미확인 빌드에서는 시작 시 점검해 필요한 기능이 없는 부분만 끄고 메인 메뉴에 '아직 확인되지 않은 빌드' 안내를 빌드당 1회 표시하며, 화면 기반 AI 추천은 정상 작동하되 기록은 '미검증'으로 표시되어 확인 전까지 AI 학습에서 제외됩니다.

## 주요 기능

- **인게임 AI 추천 확률 표시:** 카드, 유물, 포션, 이벤트, 휴식 장소, 상점, 지도 경로 및 전투 선택지에 pqp AI 추천 확률(`%`)을 표시합니다.
- **멀티플레이 AI 동료:** 멀티플레이 로비에서 호스트가 조종하는 AI 동료를 추가해 함께 플레이할 수 있습니다.
- **원본 규칙으로 플레이:** 설정 토글을 통해 일반 싱글플레이 및 멀티플레이 런에서 게임을 재시작하지 않고도 원본 콘텐츠 풀을 사용하고 다른 모드의 게임 로직 패치를 일시 중지할 수 있습니다.
- **고정 내장형 AI 모델:** `PqpAiGuideOffline/policy/` 폴더에 SHA-256 해시로 검증되는 고정 AI 모델 체크포인트가 포함됩니다.

## 포함되지 않는 기능 (완전 오프라인)

- **인터넷 연결 없음:** 네트워크에 전혀 연결하지 않습니다.
- **기록 및 업로드 없음:** 플레이 기록 저장, 리플레이 업로드, 학습 데이터 전송을 일절 수행하지 않습니다.
- **온라인 메뉴 및 동의 창 없음:** 첫 실행 데이터 제공 동의 창, 게임 내 **‘내 리플레이’** 및 **‘로컬 저장 공간’** 메뉴, 모델 자동 업데이트, 외부 웹사이트 연결 기능이 없습니다.

## 설치 방법 및 주의사항

1. 이 릴리스에서 `{{ZIP}}` 파일을 내려받아 `<game>\mods\` 폴더(*Slay the Spire 2*가 설치된 폴더 안의 `mods` 폴더)에 압축을 풉니다(`<game>\mods\PqpAiGuideOffline\` 폴더가 생성됩니다).
2. **두 에디션 중 하나만 사용:** 온라인 에디션(**pqp AI Guide & Replay / 피큐피 AI 가이드 & 리플레이**)과 동시에 켜 두지 마세요. 온라인 에디션이 활성화되어 있으면 오프라인 에디션은 자동으로 대기 상태가 되어 아무 동작도 하지 않습니다.

## 라이선스 안내

- **소스 코드 (`AGPL-3.0-or-later`):** 모드의 소스 코드(<https://github.com/moooohung/sts2-pqp-ai-guide>)는 `AGPL-3.0-or-later` 라이선스(`LICENSE` 및 `LICENSE-EXCEPTION.md`)가 적용됩니다.
- **내장 AI 모델 가중치 (`PqpAiGuideOffline/policy/MODEL-LICENSE.md`):** 소스 코드의 AGPL-3.0 라이선스는 모델 가중치에 적용되지 않습니다. `PqpAiGuideOffline/policy/MODEL-LICENSE.md`에 따라 모델 가중치는 본 모드 내부에서만 사용할 수 있으며, 별도 추출, 수정, 재배포 및 타 모델 학습·증류에 사용하는 행위는 금지됩니다.

*본 프로젝트는 Mega Crit과 제휴 관계가 아닙니다.*