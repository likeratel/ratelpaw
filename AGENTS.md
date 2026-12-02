# ratelpaw

키보드로 앱·파일·명령을 찾아 실행하는 런처. 이름은 ratelpaw로 확정했다. Tauri 2 + React + TypeScript, Rust core. macOS 우선, Windows는 CI에서 빌드·테스트만 확인한다. Linux는 지원하지 않는다.

- 라이선스는 MIT다. 로컬 Git 커밋은 허용되지만 push·릴리스·배포·저장소 공개 범위 변경은 사용자 요청이 해당 행동까지 허용하는지 확인한다.
- UI와 core는 `CONTRACT.md`의 명령·이벤트로만 통신한다. 계약을 바꾸면 `CONTRACT.md`, Rust 모델, `src/bridge/types.ts`의 zod 스키마, `src/bridge/fakeBridge.ts`를 함께 고친다.
- 앱은 네트워크를 사용하지 않는다. 예외는 사용자가 Quicklink, 웹 검색 항목, 번역 항목(`tr <문장>`: 설정에서 고른 번역 사이트로 문장을 보내고 저장하지 않음), 브라우저 북마크 항목(그 북마크가 있던 브라우저로 URL을 엶), 주소 항목(입력한 주소를 기본 브라우저로 엶)을 실행해 브라우저로 URL을 여는 것뿐이다. 입력하는 동안에는 아무것도 보내지 않는다(검색 제안 요청 등 금지). 검색어·클립보드·파일 목록을 외부로 보내는 기능을 추가하지 않는다.
- 설정과 데이터는 앱 데이터 폴더(설정은 `settings.json`)에만 저장한다. 설정 형식을 바꾸면 `version`을 올리거나, 새 필드에 기본값을 둬 이전 파일이 계속 읽히게 한다.
- 결과 제공자(`src-tauri/src/launcher`)는 검색과 키→`Action` 변환만 한다. 실행 부작용은 `launcher/action.rs`의 `execute` 한 곳에 둔다.
- IPC 입력은 core에서 검증하고 범위 밖 값은 거부한다. UI가 보낸 경로·명령 문자열을 그대로 실행하지 않고, 결과 id는 core가 만든 것만 받는다.
- 셸 문자열 조합으로 명령을 실행하지 않는다. 앱·파일·스크립트 실행은 OS API나 인자 배열을 쓴다.
- 플랫폼 전용 코드는 `#[cfg(target_os)]`로 분리하고 Windows에서도 컴파일되게 유지한다.
- 실패를 성공처럼 표시하지 않는다(단축키 등록 실패는 `unavailableShortcuts`와 설정 창 안내로, 실행·저장 실패는 오류로 보여 준다).
- 단축키는 물리 키(`KeyboardEvent.code`) 기준으로 처리해 한글 입력 상태에서도 동작하게 한다. 검색 입력은 IME 조합 중에도 결과를 갱신한다.
- README에 실제 지원 범위, 필요한 권한, 검증 한계를 기록한다.
- TypeScript 확인: `pnpm check`, `pnpm test`, `pnpm build`, `pnpm test:e2e`, `pnpm format:check`.
- Rust 확인: `cargo fmt --check`, `cargo test`, `cargo clippy --all-targets -- -D warnings` (src-tauri).
- 실제 단축키·포커스·창 동작은 사용자가 직접 확인한다. 검증 중에 사용자 화면을 클릭·입력하거나 포커스를 빼앗지 않는다.
- 릴리스를 게시했거나 빌드한 앱을 Applications에 설치한 뒤에는 프로젝트 안에 남은 앱 번들(`src-tauri/target/**/bundle/macos/*.app`)을 지운다. 남겨 두면 Spotlight와 ratelpaw 앱 검색에 설치본과 빌드 산출물이 함께 나온다. DMG 등 릴리스 산출물은 지우지 않는다.
- 앱은 `/Applications` 한 곳에만 설치한다. 새 빌드를 설치할 때는 기존 번들을 교체하고, `~/Applications` 등 다른 위치에 사본을 두지 않는다.
