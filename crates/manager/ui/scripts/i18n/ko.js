import { withDirection, withObject, withSubject } from "./korean.js";

const appGroup = ({ name, others }) => (others ? `${name} 외 ${others}개` : name);

export default {
  "document.title": "PWA Runtime 관리자",
  "page.title": "설치한 앱",
  "page.summary.using": ({ total, open }) => `${total}개 중 ${open}개를 쓰고 있어요`,
  "page.summary.installed": ({ total }) => `${total}개 설치돼 있어요`,
  "page.summary.memory": ({ size }) => `메모리 ${size}`,
  "list.label": "앱 목록",

  "state.active": "실행 중",
  "state.idle": "최소화",
  "state.hibernating": "쉬는 중",
  "state.hibernated": "쉬는 중",
  "state.closing": "닫는 중",

  "app.open": "열기",
  "app.show": "보기",
  "app.more": "더보기",
  "app.moreLabel": ({ name }) => `${name} 더보기`,
  "app.manageLabel": ({ name }) => `${name} 관리`,
  "app.updateBadge": "업데이트",

  "actions.update": "업데이트",
  "actions.updateDetail": ({ name, icon }) =>
    name && icon ? "이름과 아이콘이 바뀌어요" : name ? "이름이 바뀌어요" : "아이콘이 바뀌어요",
  "actions.rename": "이름 바꾸기",
  "actions.resetName": "사이트 이름으로 되돌리기",
  "actions.changeIcon": "아이콘 바꾸기",
  "actions.changeIconDetail": "PNG, JPG, ICO 등",
  "actions.resetIcon": "사이트 아이콘으로 되돌리기",
  "actions.sleepAfter": "자동으로 메모리 비우기",
  "actions.memory": "메모리",
  "actions.data": "데이터",
  "actions.delete": "삭제",
  "actions.openApp": "앱 열기",
  "actions.showApp": "앱 보기",

  "delete.title": ({ name }) => `${withObject(name)} 삭제할까요?`,
  "delete.desc": "데이터를 지우면 로그인도 다시 해야 해요.",
  "delete.purge": "저장된 데이터도 함께 지우기",
  "update.title": "이렇게 바뀌어요",
  "update.desc": ({ name, icon }) =>
    `앱에서 ${name && icon ? "새 이름과 아이콘을" : name ? "새 이름을" : "새 아이콘을"} 보냈어요. 사이트 주소는 그대로예요.`,
  "update.now": "지금",
  "update.next": "바뀐 뒤",
  "update.confirm": "업데이트",

  "common.cancel": "취소",
  "common.save": "저장",
  "rename.title": "이름 바꾸기",
  "rename.desc": "시작 메뉴와 바탕 화면 바로가기 이름도 함께 바뀌어요.",
  "rename.label": "앱 이름",
  "sleep.title": "최소화한 뒤 메모리를 비우기까지",
  "sleep.desc": "메모리를 비운 앱은 '쉬는 중'으로 표시되고, 다시 열면 페이지를 새로 불러와요. 소리를 내거나 통화, 다운로드 중일 때는 비우지 않아요.",
  "sleep.current": "지금 설정",
  "sleep.delay": ({ secs }) => (secs % 3600 === 0 ? `${secs / 3600}시간` : secs % 60 === 0 ? `${secs / 60}분` : `${secs}초`),
  "sleep.choice": ({ secs }, tr) => (secs === 0 ? "비우지 않음" : `${tr("sleep.delay", { secs })} 뒤`),
  "sleep.summary": ({ secs }, tr) => (secs === 0 ? "비우지 않음" : `최소화 ${tr("sleep.delay", { secs })} 뒤`),
  "common.delete": "삭제",

  "damaged.title": ({ count }) => `등록 정보가 손상된 앱이 ${count}개 있어요`,
  "damaged.desc": ({ ids }) => `${ids} · 앱 데이터는 그대로예요. 아래 명령으로 다시 설치하면 고쳐져요`,
  "memory.title": (group) => `최소화한 ${withSubject(appGroup(group))} 메모리를 쓰고 있어요`,
  "memory.desc": "다시 열면 처음부터 불러와요",
  "memory.release": "메모리 비우기",

  "runtime.title": "PWA Runtime 새 버전이 나왔어요",
  "runtime.versions": ({ current, next }) => `지금 ${current}, 새 버전 ${next}`,
  "runtime.update": "업데이트",
  "runtime.installing": "받는 중이에요",
  "runtime.installedTitle": ({ version }) => `${version} 버전을 받았어요`,
  "runtime.installedDesc": "앱과 관리 화면을 모두 닫았다가 다시 열면 적용돼요",
  "runtime.failedTitle": "업데이트하지 못했어요",
  "runtime.failedDesc": "잠시 뒤에 다시 해 주세요",
  "runtime.retry": "다시 시도",

  "storage.title": "저장 공간",
  "storage.totalLabel": ({ size }) => `전체 ${size}`,
  "storage.cleanable": ({ size }) => `정리할 수 있는 공간 ${size}`,
  "storage.cleanup": "정리하기",
  "storage.measuring": "용량을 계산하는 중…",

  "cleanup.title": "공간 정리",
  "cleanup.desc": "로그인과 앱에 저장한 내용은 그대로 남아요.",
  "cleanup.cache": "캐시",
  "cleanup.cacheHint": "앱을 다시 열 때 새로 받아요",
  "cleanup.cacheHintRunning": "앱을 모두 닫으면 비울 수 있어요",
  "cleanup.confirm": ({ size }) => `${size} 비우기`,
  "cleanup.confirmEmpty": "비우기",

  "empty.title": "아직 설치한 앱이 없어요",
  "empty.desc": "브라우저 확장 프로그램에서 앱으로 설치할 수 있어요",

  "toast.deleted": ({ name }) => `${withObject(name)} 삭제했어요`,
  "toast.freed": ({ size }) => `${withObject(size)} 비웠어요`,
  "toast.memoryReleased": "메모리를 비웠어요",
  "toast.renamed": ({ name }) => `이름을 ${withDirection(name)} 바꿨어요`,
  "toast.nameReset": ({ name }) => `사이트 이름 ${withDirection(name)} 되돌렸어요`,
  "toast.iconChanged": ({ name }) => `${name} 아이콘을 바꿨어요`,
  "toast.sleepAfterSet": ({ name, secs, delay }) =>
    secs === 0
      ? `이제 ${withObject(name)} 최소화해도 메모리를 비우지 않아요`
      : `이제 ${withObject(name)} 최소화하면 ${delay} 뒤에 메모리를 비워요`,
  "toast.iconReset": ({ name }) => `${name} 아이콘을 사이트 아이콘으로 되돌렸어요`,
  "toast.updated": ({ name }) => `${withObject(name)} 업데이트했어요`,

  "error.engine_running": "앱을 모두 닫은 뒤에 다시 해 주세요",
  "error.app_open": "앱을 먼저 닫아 주세요",
  "error.not_installed": "설치되지 않은 앱이에요",
  "error.nothing_selected": "비울 항목을 골라 주세요",
  "error.no_update": "새 업데이트가 없어요",
  "error.bad_sleep_after": "메모리를 비우기까지 시간은 5초에서 24시간 사이로 정하거나, 비우지 않게 해 주세요",
  "error.bad_name": "이름은 1자에서 80자 사이로 적어 주세요",
  "error.bad_icon_image": "아이콘으로 쓸 수 없는 파일이에요. 20MB 이하의 PNG, JPG, ICO, BMP, WebP 이미지를 골라 주세요",
  "error.old_data_in_use": "전에 지운 이 앱의 데이터가 아직 사용 중이에요. 앱을 모두 닫은 뒤 다시 설치해 주세요",
};
