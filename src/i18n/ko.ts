import type { MessageKey } from "./en";

export const ko: Readonly<Record<MessageKey, string>> = {
  "app.name": "ratelpaw",
  "common.errorWithDetail": "{summary} {detail}",

  "panel.label": "ratelpaw",
  "panel.search": "검색",
  "panel.placeholder": "앱, 명령 검색…",
  "panel.filesMode": "파일",
  "panel.filesSearch": "파일 검색",
  "panel.filesPlaceholder": "파일 이름으로 검색…",
  "panel.filesHint": "파일 이름을 입력하세요.",
  "panel.results": "결과",
  "panel.empty": "일치하는 항목이 없습니다. 더 짧게 입력해 보세요.",
  "panel.loading": "검색 중…",
  "panel.searchFailed": "검색하지 못했습니다.",
  "panel.runFailed": "“{title}” 실행에 실패했습니다.",
  "panel.hideFailed": "패널을 닫지 못했습니다.",
  "panel.hint.run": "실행",
  "panel.hint.close": "닫기",
  "panel.kind.command": "명령",
  "panel.kind.app": "앱",
  "panel.kind.file": "파일",
  "panel.hint.revealFinder": "Finder에서 보기",
  "panel.hint.revealExplorer": "탐색기에서 보기",
  "panel.revealFailed": "“{title}”의 위치를 보여 주지 못했습니다.",
  "panel.windowFailed": "창을 배치하지 못했습니다.",
  "panel.windowMissed": "마지막 창 명령이 실행되지 않았습니다: {detail}",
  "panel.kind.script": "스크립트",
  "panel.kind.quicklink": "퀵링크",
  "panel.kind.web": "웹",
  "panel.kind.setting": "설정",
  "panel.kind.translate": "번역",
  "panel.section.web": "웹 검색",
  "panel.section.app": "앱",
  "panel.section.file": "파일",
  "panel.section.command": "명령",
  "panel.section.script": "스크립트",
  "panel.section.quicklink": "퀵링크",
  "panel.section.setting": "설정",
  "panel.section.settingMac": "시스템 설정",
  "panel.section.translate": "번역",
  "panel.noLocal":
    "이 컴퓨터에서 찾은 항목이 없습니다. 아래에서 웹을 검색해 보세요.",
  "panel.hint.quickRun": "바로 실행",
  "panel.hint.clipboard": "클립보드 기록",
  "panel.hint.argument": "인자 입력",
  "panel.hint.back": "뒤로",
  "panel.hint.copy": "복사",
  "panel.argumentFor": "{title}에 넘길 값",
  "panel.argumentNeeded": "“{title}”에 넣을 내용을 입력하세요.",
  "panel.scriptRunning": "“{title}” 실행 중…",
  "panel.scriptMissed": "마지막 스크립트가 성공하지 못했습니다: {detail}",
  "output.label": "{title} 출력",

  "permission.title": "ratelpaw가 창을 옮기도록 허용해 주세요",
  "permission.why":
    "창 단축키와 창 명령은 다른 앱의 창을 옮깁니다. macOS는 개인정보 보호 및 보안 › 손쉬운 사용에서 켠 앱에만 이를 허용합니다.",
  "permission.note":
    "ratelpaw가 이미 목록에 있는데도 안 되면 −로 지운 뒤 +로 ratelpaw 앱을 다시 추가하세요(새 빌드를 설치한 뒤에 필요합니다).",
  "permission.open": "시스템 설정 열기",
  "permission.close": "닫기",
  "permission.granted": "허용되었습니다. 이제 창을 옮길 수 있습니다.",
  "permission.openFailed": "시스템 설정을 열지 못했습니다.",
  "permission.closeFailed": "이 창을 닫지 못했습니다.",
  "output.exitCode": "종료 코드 {code}",
  "output.timedOut": "{seconds}초가 지나 중지됨",
  "output.signal": "시그널로 종료됨",
  "output.empty": "출력이 없습니다.",
  "output.truncated": "출력의 처음 64KB만 표시합니다.",
  "output.copy": "출력 복사",
  "output.copied": "출력을 복사했습니다.",
  "output.copyFailed": "출력을 복사하지 못했습니다.",

  "clipboard.label": "클립보드 기록",
  "clipboard.search": "클립보드 기록 검색",
  "clipboard.placeholder": "클립보드 기록 검색…",
  "clipboard.items": "클립보드 항목",
  "clipboard.preview": "미리보기",
  "clipboard.actions": "항목 동작",
  "clipboard.loading": "불러오는 중…",
  "clipboard.empty":
    "아직 복사한 항목이 없습니다. 복사한 텍스트와 이미지가 여기에 표시됩니다.",
  "clipboard.noMatches": "일치하는 항목 없음",
  "clipboard.loadFailed": "클립보드 기록을 불러오지 못했습니다.",
  "clipboard.imageSize": "이미지, {width}×{height}",
  "clipboard.characters": "{count}자",
  "clipboard.truncated": "전체 {count}자 중 처음 {shown}자만 표시합니다.",
  "clipboard.unknownApp": "알 수 없는 앱",
  "clipboard.meta.source": "복사한 앱",
  "clipboard.meta.copied": "복사한 시각",
  "clipboard.meta.content": "내용",
  "clipboard.pause": "기록 일시 중지",
  "clipboard.resume": "기록 다시 시작",
  "clipboard.paused":
    "기록이 일시 중지되었습니다. 새로 복사한 항목은 저장하지 않습니다.",
  "clipboard.recordingFailed": "기록 상태를 바꾸지 못했습니다.",
  "clipboard.hint.paste": "붙여넣기",
  "clipboard.hint.copy": "복사",
  "clipboard.hint.delete": "삭제",
  "clipboard.hint.clear": "모두 지우기",
  "clipboard.hint.close": "닫기",
  "clipboard.action.paste": "붙여넣기",
  "clipboard.action.delete": "삭제",
  "clipboard.action.clearAll": "모두 지우기…",
  "clipboard.confirmClear":
    "클립보드 기록의 모든 항목을 삭제할까요? 되돌릴 수 없습니다.",
  "clipboard.confirmClearAction": "모두 삭제",
  "clipboard.cancel": "취소",
  "clipboard.openAccessibility": "손쉬운 사용 설정 열기",
  "clipboard.pasteNeedsPermission":
    "ratelpaw에 손쉬운 사용 권한이 생길 때까지 ↵는 복사만 합니다.",
  "clipboard.permissionFailed": "손쉬운 사용 설정을 열지 못했습니다.",
  "clipboard.copyFailed": "항목을 클립보드에 넣지 못했습니다.",
  "clipboard.deleteFailed": "항목을 삭제하지 못했습니다.",
  "clipboard.clearFailed": "클립보드 기록을 지우지 못했습니다.",

  "settings.title": "ratelpaw 설정",
  "settings.loading": "설정을 불러오는 중…",
  "settings.loadFailed": "설정을 불러오지 못했습니다.",
  "settings.unreadable":
    "설정 파일을 읽지 못해 아래 기본값을 쓰고 있습니다. 저장하기 전까지 클립보드 기록은 항목을 더 일찍 지우지 않고 최대 365일(5,000개)까지 보관합니다.",
  "settings.save": "저장",
  "settings.saving": "저장 중…",
  "settings.saved": "설정을 저장했습니다.",
  "settings.saveFailed": "설정을 저장하지 못했습니다.",
  "settings.unsaved": "저장하지 않은 변경 사항",

  "settings.shortcuts": "단축키",
  "settings.shortcutsHint":
    "어디서든 누르면 검색 패널, 파일 검색, 클립보드 기록을 열거나 앞에 있는 창을 배치합니다. 키 위치로 인식하므로 입력 언어와 관계없이 동작합니다.",
  "settings.shortcut.togglePanel": "ratelpaw 열기",
  "settings.shortcut.disabled": "사용 안 함",
  "settings.shortcut.recording": "키를 누르세요…",
  "settings.shortcut.clear": "{name} 끄기",
  "settings.shortcut.needsModifier":
    "Command, Control 또는 Option/Alt를 함께 누르세요.",
  "settings.shortcut.unsupported": "이 키는 단축키로 쓸 수 없습니다.",
  "settings.shortcut.unavailable":
    "{shortcut} 단축키가 동작하지 않습니다. 다른 앱이 사용 중이라 ratelpaw가 등록하지 못했습니다. 해결할 때까지 메뉴 막대 아이콘으로 ratelpaw를 여세요.",
  "settings.shortcut.spotlight":
    "⌘Space는 Spotlight가 사용합니다. ratelpaw에서 쓰려면 시스템 설정 › 키보드 › 키보드 단축키 › Spotlight에서 ‘Spotlight 검색 보기’를 끈 뒤 여기서 저장을 누르세요.",
  "settings.shortcut.finderSearch":
    "Finder 검색 윈도우 단축키이거나 다른 앱이 사용 중일 수 있습니다. Finder 단축키라면 시스템 설정 › 키보드 › 키보드 단축키 › Spotlight에서 ‘Finder 검색 윈도우 보기’를 끈 뒤 여기서 저장을 누르세요. 그렇지 않다면 그 단축키를 쓰는 앱을 종료하거나 설정을 바꾸세요. 다른 단축키를 녹화해도 됩니다.",
  "settings.shortcut.otherApp":
    "그 단축키를 쓰는 앱을 종료하거나 설정을 바꾼 뒤 여기서 저장을 누르세요. 다른 단축키를 녹화해도 됩니다.",

  "settings.shortcut.clipboardHistory": "클립보드 기록 열기",
  "settings.shortcut.unavailableClipboard":
    "{shortcut} 단축키가 동작하지 않습니다. 다른 앱이 사용 중이라 ratelpaw가 등록하지 못했습니다. 해결할 때까지 검색 패널의 ‘클립보드 기록’ 명령으로 여세요.",
  "settings.shortcut.fileSearch": "파일 검색",
  "settings.shortcut.unavailableFileSearch":
    "{shortcut} 단축키가 동작하지 않습니다. 다른 앱이 사용 중이라 ratelpaw가 등록하지 못했습니다. 해결할 때까지 검색 패널의 ‘파일 검색’ 명령으로 파일을 찾으세요.",
  "settings.shortcut.windowLeftHalf": "창: 왼쪽 절반",
  "settings.shortcut.windowRightHalf": "창: 오른쪽 절반",
  "settings.shortcut.windowTopHalf": "창: 위쪽 절반",
  "settings.shortcut.windowBottomHalf": "창: 아래쪽 절반",
  "settings.shortcut.windowMaximize": "창: 최대화",
  "settings.shortcut.windowCenter": "창: 가운데로",
  "settings.shortcut.windowNextDisplay": "창: 다음 디스플레이",
  "settings.shortcut.windowTopLeftQuarter": "창: 왼쪽 위 1/4",
  "settings.shortcut.windowTopRightQuarter": "창: 오른쪽 위 1/4",
  "settings.shortcut.windowBottomLeftQuarter": "창: 왼쪽 아래 1/4",
  "settings.shortcut.windowBottomRightQuarter": "창: 오른쪽 아래 1/4",
  "settings.shortcut.windowFirstThird": "창: 첫 1/3",
  "settings.shortcut.windowCenterThird": "창: 가운데 1/3",
  "settings.shortcut.windowLastThird": "창: 마지막 1/3",
  "settings.shortcut.windowFirstTwoThirds": "창: 첫 2/3",
  "settings.shortcut.windowLastTwoThirds": "창: 마지막 2/3",
  "settings.shortcut.unavailableWindow":
    "{shortcut} 단축키가 동작하지 않습니다. 다른 앱이 사용 중이라 ratelpaw가 등록하지 못했습니다. 해결할 때까지 검색 패널의 창 명령을 사용하세요.",
  "settings.windowManagerRunning":
    "실행 중인 창 관리 앱: {app}. 창 단축키가 겹칠 수 있습니다.",
  "settings.clipboard": "클립보드 기록",
  "settings.clipboard.record": "클립보드 기록 저장",
  "settings.clipboard.hint":
    "복사한 텍스트와 이미지는 이 컴퓨터의 ratelpaw 데이터 폴더에 암호화하지 않고 {days}일 또는 최근 {items}개까지 보관합니다. 복사한 앱이 비공개로 표시한 항목과 제외 앱이 앞에 있을 때 복사한 내용은 저장하지 않습니다. 다만 브라우저 확장이나 명령줄 도구로 복사한 비밀번호 등은 저장될 수 있습니다. README의 한계를 참고하세요.",

  "settings.scripts": "스크립트 명령",
  "settings.scripts.hint":
    "이 폴더에서 맨 위 근처에 “# @ratelpaw.title 내 스크립트” 같은 주석 줄이 있는 스크립트가 검색 패널에 나타납니다. macOS에서는 실행 권한(chmod +x)이 있어야 하고 다른 사용자가 수정할 수 없어야 합니다.",
  "settings.scripts.folder": "폴더",
  "settings.scripts.shared":
    "이 폴더는 다운로드 폴더, 동기화 폴더(iCloud Drive, Dropbox, OneDrive 등), 또는 다른 계정과 공유하는 폴더 안에 있습니다. 그곳에 들어온 파일이 명령이 될 수 있으니 나만 쓰는 폴더를 사용하세요.",
  "settings.scripts.leftOut": "파일 {count}개를 제외했습니다: {files}.",
  "settings.scripts.leftOut.outsideFolder": "{file}(폴더 밖을 가리키는 링크)",
  "settings.scripts.leftOut.unsafeFile": "{file}(chmod go-w 필요)",
  "settings.scripts.leftOut.unsafeFolder":
    "{file}(링크가 지나는 폴더에 chmod go-w 필요)",
  "settings.quicklinks.dropped":
    "퀵링크 {count}개를 불러오지 못해 제외했습니다. 여기서 저장하기 전까지는 설정 파일에 남아 있고, 그동안 클립보드 기록 일시 중지는 이번 세션에만 적용됩니다.",
  "settings.quicklinks": "퀵링크",
  "settings.quicklinks.hint":
    "검색 패널에서 여는 링크입니다. 입력한 내용이 들어갈 자리에 {query}를 넣으세요. 키워드, 공백, 내용을 이어서 입력하면 바로 열 수 있습니다. http, https, mailto 링크만 허용합니다.",
  "settings.quicklinks.empty": "아직 퀵링크가 없습니다.",
  "settings.quicklinks.list": "내 퀵링크",
  "settings.quicklinks.name": "이름",
  "settings.quicklinks.url": "URL",
  "settings.quicklinks.keyword": "키워드(선택)",
  "settings.quicklinks.add": "퀵링크 추가",
  "settings.quicklinks.remove": "{name} 삭제",
  "settings.quicklinks.problem.name": "100자 이내로 이름을 입력하세요.",
  "settings.quicklinks.problem.scheme":
    "http://, https://, mailto: 링크만 허용합니다.",
  "settings.quicklinks.problem.invalid": "올바른 링크가 아닙니다.",
  "settings.quicklinks.problem.host":
    "{query}는 링크 주소(호스트)에 넣을 수 없습니다. 경로나 ? 뒤에 넣으세요.",
  "settings.quicklinks.problem.spaces":
    "링크에는 공백을 넣을 수 없습니다. %20으로 적으세요.",
  "settings.quicklinks.problem.length": "2048자 이내로 링크를 입력하세요.",
  "settings.quicklinks.problem.keyword":
    "키워드는 공백 없이 32자 이내여야 하며, 두 퀵링크가 같은 키워드를 쓸 수 없습니다.",
  "settings.quicklinks.problem.full": "퀵링크는 100개까지 만들 수 있습니다.",

  "settings.general": "일반",
  "settings.launchAtLogin": "로그인할 때 ratelpaw 열기",
  "settings.language": "언어",
  "settings.language.system": "시스템 언어",
  "settings.inputSource": "패널을 열 때 입력 소스",
  "settings.inputSource.hint":
    "패널이 열려 있는 동안 이 입력 소스로 바꾸고, 패널이 닫히면 전에 쓰던 입력 소스로 되돌립니다.",
  "settings.inputSource.none": "바꾸지 않음",
  "settings.inputSource.goneOption": "{id} (사용할 수 없음)",
  "settings.inputSource.gone":
    "선택한 입력 소스를 이 컴퓨터에서 더 이상 쓸 수 없어서 입력 소스를 바꾸지 않습니다. 다른 입력 소스나 ‘바꾸지 않음’을 고르세요.",
  "settings.inputSource.loadFailed": "입력 소스 목록을 불러오지 못했습니다.",
  "settings.inputSource.empty":
    "이 컴퓨터에는 고를 수 있는 입력 소스가 없습니다.",
  "settings.sections": "섹션",
  "settings.invalid": "저장하기 전에 위에 표시된 항목을 고치세요.",
  "settings.pending":
    "입력했지만 아직 추가하지 않은 제외 앱이나 퀵링크가 있습니다. 저장하기 전에 추가하거나 입력란을 비우세요. 퀵링크를 수정하는 중이면 수정을 마치거나 취소하세요.",
  "settings.shortcut.reset": "{name} 단축키를 기본값({shortcut})으로 되돌리기",
  "settings.shortcut.resetDisabled": "{name} 단축키를 기본값으로 되돌리기",

  "settings.clipboard.retention": "보관 기준",
  "settings.clipboard.maxDays": "보관 기간(일)",
  "settings.clipboard.maxItems": "최대 보관 개수",
  "settings.clipboard.numberProblem":
    "{min}부터 {max}까지의 정수를 입력하세요.",
  "settings.clipboard.excluded": "제외 앱",
  "settings.clipboard.excludedHint.macos":
    "이 앱들이 앞에 있을 때 복사한 내용은 저장하지 않습니다. 앞에 있는 앱은 500ms마다 확인하므로, 복사한 뒤 바로 다른 앱으로 넘어가면 저장될 수 있습니다(README의 한계 참고). 앱은 번들 ID(예: com.1password.1password)로 적습니다.",
  "settings.clipboard.excludedHint.windows":
    "이 앱들이 앞에 있을 때 복사한 내용은 저장하지 않습니다. 앞에 있는 앱은 500ms마다 확인하므로, 복사한 뒤 바로 다른 앱으로 넘어가면 저장될 수 있습니다(README의 한계 참고). 앱은 실행 파일 이름(예: 1Password.exe)으로 적습니다.",
  "settings.clipboard.excludedList": "제외 앱({count}개)",
  "settings.clipboard.excludedEmpty": "제외한 앱이 없습니다.",
  "settings.clipboard.excludedNew.macos": "번들 ID",
  "settings.clipboard.excludedNew.windows": "실행 파일 이름",
  "settings.clipboard.excludedAdd": "추가",
  "settings.clipboard.excludedChoose": "앱 선택…",
  "settings.clipboard.excludedReset": "기본값으로 되돌리기",
  "settings.clipboard.excludedRemove": "{app} 삭제",
  "settings.clipboard.excludedProblem.invalid":
    "제어 문자 없이 255자 이내로 앱 식별자를 입력하세요.",
  "settings.clipboard.excludedProblem.duplicate":
    "목록에 이미 있는 앱입니다: {app}",
  "settings.clipboard.excludedProblem.full":
    "목록에는 앱을 100개까지 넣을 수 있습니다.",
  "settings.clipboard.chooseFailed": "앱을 선택하지 못했습니다.",
  "settings.clipboard.chooseRefused": "그 앱을 사용할 수 없습니다.",
  "settings.clipboard.clear": "클립보드 기록 지우기…",
  "settings.clipboard.confirmClear":
    "클립보드 기록의 모든 항목을 지금 삭제할까요? 되돌릴 수 없으며 저장을 누르지 않아도 바로 삭제됩니다.",
  "settings.clipboard.confirmClearAction": "모두 삭제",
  "settings.clipboard.cancel": "취소",
  "settings.clipboard.clearing": "지우는 중…",
  "settings.clipboard.cleared": "클립보드 기록을 지웠습니다.",
  "settings.clipboard.clearFailed": "클립보드 기록을 지우지 못했습니다.",

  "settings.scripts.default": "기본 폴더",
  "settings.scripts.custom": "선택한 폴더",
  "settings.scripts.pending": "저장하면 적용됩니다.",
  "settings.scripts.choose": "폴더 선택…",
  "settings.scripts.openFinder": "Finder에서 보기",
  "settings.scripts.openExplorer": "탐색기에서 보기",
  "settings.scripts.openPending": "새 폴더를 보려면 먼저 저장하세요.",
  "settings.scripts.useDefault": "기본 폴더 사용",
  "settings.scripts.chooseFailed": "그 폴더를 사용할 수 없습니다.",
  "settings.scripts.openFailed": "스크립트 폴더를 보여 주지 못했습니다.",
  "settings.scripts.leftOutMore":
    "파일 {count}개를 제외했습니다: {files} 외 {more}개.",

  "settings.quicklinks.edit": "{name} 편집",
  "settings.quicklinks.moveUp": "{name} 위로 이동",
  "settings.quicklinks.moveDown": "{name} 아래로 이동",
  "settings.quicklinks.editing": "“{name}” 편집 중",
  "settings.quicklinks.newLink": "새 퀵링크",
  "settings.quicklinks.update": "퀵링크 수정",
  "settings.quicklinks.cancelEdit": "취소",

  "settings.webSearch": "웹 검색",
  "settings.webSearch.hint":
    "검색 패널에 입력하면 결과 아래에 입력한 내용으로 웹을 검색하는 항목이 나옵니다. 기본 브라우저 항목이 먼저 나오고, 다른 브라우저 항목이 이어집니다. 입력하는 동안에는 아무것도 보내지 않으며, 항목을 실행해야 브라우저에서 검색이 열립니다.",
  "settings.webSearch.engine": "검색 엔진",
  "settings.translator": "번역 사이트",
  "settings.translator.hint":
    "tr이나 번역, 공백, 문장을 입력하면 이 사이트에서 번역합니다. 한국어는 영어로, 그 밖의 언어는 한국어로 옮깁니다. 행을 실행하기 전에는 아무것도 보내지 않습니다.",
  "settings.translator.google": "Google 번역",
  "settings.translator.papago": "파파고",
  "settings.translator.deepl": "DeepL",
  "settings.webSearch.engine.google": "Google",
  "settings.webSearch.engine.naver": "네이버",
  "settings.webSearch.engine.duckDuckGo": "DuckDuckGo",
  "settings.webSearch.engine.bing": "Bing",
  "settings.webSearch.engine.custom": "직접 입력한 URL",
  "settings.webSearch.engine.off": "끄기",
  "settings.webSearch.customUrl": "검색 URL",
  "settings.webSearch.problem.empty":
    "입력한 내용이 들어갈 자리에 {query}를 넣은 검색 URL을 입력하세요.",
  "settings.webSearch.problem.scheme":
    "검색 URL은 http:// 또는 https://로 시작해야 합니다.",
  "settings.webSearch.problem.query":
    "입력한 내용이 들어갈 자리에 {query}를 넣으세요.",
  "settings.webSearch.problem.length":
    "검색 URL은 2048자까지 입력할 수 있습니다.",

  "settings.about": "정보",
  "settings.about.version": "버전 {version}",
  "settings.about.description":
    "오프라인에서 동작하는 키보드 런처입니다. 퀵링크나 웹 검색 항목을 실행할 때만 네트워크를 사용합니다.",
  "settings.about.license": "MIT 라이선스",
  "settings.about.copyright":
    "Copyright © 2026 likeratel and ratelpaw contributors",
  "settings.about.font":
    "글꼴: Pretendard, © 2021 Kil Hyung-jin, SIL Open Font License 1.1",
};
