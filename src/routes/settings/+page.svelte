<script lang="ts">
  import { onMount } from "svelte";
  import { open } from "@tauri-apps/plugin-dialog";
  import { revealItemInDir } from "@tauri-apps/plugin-opener";
  import { api, type JitenAccount, type MiningStatus, type OcrStatus, type RecsStatus, type SmartItem, type SmartStatus } from "$lib/api";
  import { ensureOcrModel, downloadPercent } from "$lib/manga/ocrModel";
  import { updates, checkForUpdates, installUpdate, loadVersion } from "$lib/updates.svelte";
  import { strings, i18n, ago } from "$lib/i18n.svelte";
  import { settings, setSetting, reloadSettings, type Settings } from "$lib/settings.svelte";
  import { status, refreshAnki, refreshHachidori, refreshDevices, syncNow, syncConfigured, deviceSummaries, hachidoriTone } from "$lib/status.svelte";
  import { setDocumentTitle } from "$lib/ui.svelte";
  import Page from "$lib/Page.svelte";
  import Icon from "$lib/Icon.svelte";
  import Section from "$lib/settings/Section.svelte";
  import Switch from "$lib/settings/Switch.svelte";
  import Choice from "$lib/settings/Choice.svelte";

  const t = strings({
    en: {
      title: "Sync & settings",
      subtitle: "Hachidori, Anki, Matcha devices and how books look",
      // Hachidori
      hachidori: "Hachidori dictionary",
      hStatus: {
        linked: "Linked",
        standalone: "Its own dictionaries",
        connecting: "Reconnecting",
        "link-failed": "Not linked yet",
        error: "Engine error",
        starting: "Starting",
        unsupported: "Windows only",
        missing: "Not set up",
      } as Record<string, string>,
      connection: "Connection",
      link: "Link to Hachidori in my browser",
      linkSub: "Use the dictionaries and settings you already have there",
      own: "Gromit's own Hachidori",
      ownSub: "Import dictionaries into Gromit Reader separately",
      relayNote: "Your browser's Hachidori shares itself through a relay on this PC: Gromit's own, or the Hachidori Relay add-on while Anki is open.",
      relay: "Run the built-in relay",
      relayState: {
        Running: "No Anki add-on needed · WebSocket on 127.0.0.1:8771",
        Anki: "Anki is open, so its Hachidori Relay add-on relays instead",
        PortBusy: "Port 8771 is in use by another program",
        Off: "Off: linking needs Anki open with the Hachidori Relay add-on",
      } as Record<string, string>,
      hachidoriSettings: "Hachidori settings",
      hachidoriSettingsSub: "Lookup blur, your custom dictionary, Anki templates, themes and keys all live in Hachidori's own settings.",
      restart: "Restart Hachidori",
      // Anki
      anki: "Anki",
      ankiConnected: "AnkiConnect connected",
      ankiOff: "Anki isn't open",
      ankiNote: "Hachidori adds the cards: its pop-up's Anki button uses the deck and note type set in Hachidori. Gromit only attaches page pictures to them.",
      pictureField: "Picture field",
      pictureFieldSub: "Where “Attach page to card” puts the page or scene picture",
      ankiUrl: "AnkiConnect address",
      mineShot: "Add the pages to cards you mine in Manga mode",
      mineShotSub: "When you add a card with Hachidori while reading manga, a picture of the pages on screen goes in its picture field",
      beaconOn: "Anki Beacon is connected, so new cards are noticed at once.",
      beaconOff: "Gromit checks Anki for new cards every couple of seconds while you read manga. To skip the wait, install the Anki Beacon add-on and add this address to its note_added URLs.",
      beaconError: (e: string) => `Can't listen for Anki Beacon: ${e}. Gromit checks Anki for new cards instead.`,
      beaconAddress: "Address for Anki Beacon",
      copy: "Copy",
      check: "Check",
      // OCR
      ocr: "OCR",
      ocrBanner: "Text in manga and scanned PDFs is found automatically",
      ocrBannerSub: (engine: string) => `Uses ${engine} · a .mokuro file next to a comic is used first`,
      ocrMissing: "The OCR model downloads the first time a page needs it",
      ocrMissingSub: (mb: number) => `PP-OCRv6 manga from Hugging Face · ${mb} MB · runs on this PC`,
      ocrDownloading: (pct: number) => `Downloading the OCR model · ${pct}%`,
      ocrFailed: "Couldn't download the OCR model",
      ocrGet: "Download now",
      ocrRetry: "Try again",
      pdfOnImport: "Read PDFs with no text layer when they're added",
      spreads: "Show manga and PDFs two pages at a time",
      spreadsSub: "Side by side, as a printed volume lies open, with the cover and wide pages on their own. The page-layout buttons in the reader switch it too",
      pdfOnImportSub: "Works through the pages in the background, so lookups are ready when you get there",
      // AI
      ai: "AI explanations",
      claudeOk: "Connected to Claude Code",
      claudeOkSub: (v: string) => `Uses the Claude Code install on this PC · ${v}`,
      claudeMissing: "Claude Code isn't set up",
      claudeMissingSub: "Install Claude Code and sign in, then come back. Explanations run through it.",
      explainLine: "Explain a line's grammar",
      explainLineSub: "Use Explain on a selection while reading",
      explainScene: "Explain the scene so far",
      explainSceneSub: "Only uses what you've already read, so no spoilers",
      recap: "Previously on…",
      recapSub: "Back to a book after a while away? It opens with a short recap of where you left off",
      recapDays: "Days away before a recap",
      model: "Model",
      modelSub: "Leave empty for Haiku 5.5, the fastest and cheapest. Type default for Claude Code's own default.",
      // Language & reading
      reading: "Language & reading",
      uiLanguage: "Interface language",
      look: "Look",
      lookTeatime: "Teatime",
      lookTeatimeSub: "A cosy British parlour: wallpaper, knitting and clay buttons",
      lookAero: "Aero",
      lookAeroSub: "Sky, hills and glass",
      detected: "Book language and text direction are detected automatically",
      detectedSub: "Japanese, English and more · vertical or horizontal follows each book",
      goal: "Daily reading goal (minutes)",
      suggest: "Suggest Japanese novels to read next",
      suggestSub: "In the library, from jiten.moe: novels like the Japanese books you've read, near the difficulty you read comfortably. jiten.moe is sent those books' titles; your reading log stays on this PC",
      unhide: (n: number) => (n === 1 ? "Bring back 1 hidden suggestion" : `Bring back ${n} hidden suggestions`),
      // Smart downloads
      smart: "Smart downloads",
      smartOn: "Keep manga ready to read",
      smartOnSub:
        "Downloads the next volumes of the manga you're reading, and the first volume of your For you picks, from mokuro.moe before you need them. Volumes you add yourself are left alone",
      room: "Space to use",
      gb: (n: number) => `${n} GB`,
      roomSub: "When it's full, volumes Gromit fetched that you've finished make room first. Any with your notes or highlights become yours and stay",
      using: (used: string, budget: string) => `${used} of ${budget}`,
      ready: (n: number) => (n === 1 ? "1 volume ready" : `${n} volumes ready`),
      coming: (n: number) => `${n} on the way`,
      waiting: (n: number) => (n === 1 ? "1 more wanted, but there's no room" : `${n} more wanted, but there's no room`),
      smartCheck: "Check now",
      smartLooking: "Looking…",
      smartLooked: (ago: string) => `Looked ${ago}`,
      noPicks: "For you picks join in once the Mokuro catalog has fetched its suggestions: open it once.",
      nothingYet: "Nothing to fetch yet. Read a volume from the Mokuro catalog and the next ones follow.",
      why: { reading: "Reading", next: "Next", pick: "For you", earlier: "Earlier", finished: "Finished" } as Record<string, string>,
      queued: "Queued",
      failed: "Failed",
      kept: (n: number) => `What's kept (${n})`,
      // Matcha
      matcha: "Matcha devices",
      server: "Sync server",
      user: "Username",
      password: "Password",
      signIn: "Sign in",
      signingIn: "Signing in…",
      signedInAs: (user: string, server: string) => `Signed in as ${user} on ${server}`,
      signOut: "Sign out",
      matching: "How books are matched",
      byName: "By file name (Matcha's default)",
      byContent: "By file content (Binary, KOReader's partial MD5)",
      matchingSub: "Use the same choice as Document Matching on your device.",
      paired: "Devices",
      syncedBooks: (ago: string, n: number) => `Synced ${ago} · ${n} ${n === 1 ? "book" : "books"}`,
      noDevices: "No device has synced a book you have here yet.",
      whatToSync: "What to sync",
      positions: "Reading positions (furthest-position badges)",
      insights: "Insights: minutes, streaks, books finished",
      syncNow: "Sync now",
      syncing: "Syncing…",
      upToDate: "Up to date",
      lastSynced: (ago: string) => `Last synced ${ago}`,
      pairHelp: "To add a device: on it, open Settings → Connectivity → CrossPoint Sync and sign in to the same server and account.",
      // VN
      vn: "VN mode",
      background: "Background",
      bgBook: "Pictures from the book",
      bgFolder: "A folder of my photos",
      bgPerBook: "One photo per book",
      linesPerScene: "Lines before the background changes",
      linesPerSceneSub: "Holds each scene for a while, like a visual novel",
      photoFolder: "Photo folder",
      musicFolder: "Music folder · VN mode and manga",
      browse: "Browse",
      speed: "Auto-advance speed",
      cpm: (n: number) => `${n} chars/min`,
      countVn: "Count VN reading in Insights",
      // About
      about: "About & updates",
      version: (v: string) => `Gromit Reader ${v}`,
      checkNow: "Check for updates",
      checking: "Checking…",
      newest: "You have the newest version",
      updateReady: (v: string) => `Version ${v} is ready`,
      install: "Install and restart",
      installing: (pct: number) => `Downloading · ${pct}%`,
      updateFailed: "Couldn't check for updates",
      autoCheck: "Check when Gromit starts",
      autoCheckSub: "New versions come from GitHub Releases and are checked against Gromit's signing key",
      // Tidepool
      tidepoolSub: "Let Tidepool see what you're reading",
      windowTitle: "Put the book title in the window name",
      windowTitleSub: "For example “吾輩は猫である — Gromit Reader”",
      logPages: "Record every page you read",
      logPagesSub: "Book, page, text and time go into a local database Tidepool can read. Insights uses it too.",
      logFile: "Reading log file",
      show: "Show in folder",
      // jiten.moe
      jitenSub: "How hard each manga in the catalog is, how much of it you know, and its For you picks.",
      jitenKey: "API key",
      jitenKeySub: "Make one on jiten.moe under Settings → API. Gromit sends it only to jiten.moe.",
      noKey: "No key",
      keyOk: "Connected",
      known: (n: string) => `jiten knows ${n} of your words`,
      knownSub: (young: string, mature: string, mastered: string, when: string) => `${young} young · ${mature} mature · ${mastered} mastered · coverage counted ${when}`,
      countAgain: "Count again",
      countQueued: "jiten is counting your coverage again. The catalog shows it within a few minutes.",
      ankiSync: "Send my Anki words to jiten each week",
      ankiSyncSub: "Reviewed cards only. jiten keeps whichever side you studied last, so nothing is lost by sending again.",
      sendNow: "Send now",
      step: {
        anki: (d: string, n: string) => `Reading your cards from Anki · ${d} of ${n}`,
        send: (d: string, n: string) => `Sending words to jiten · ${d} of ${n}`,
        coverage: () => "jiten is counting your coverage again…",
      } as Record<string, (d: string, n: string) => string>,
      lastSent: (when: string, words: string, imported: string, updated: string, skipped: string) =>
        `Sent ${when} · ${words} words: ${imported} new to jiten, ${updated} updated, ${skipped} skipped`,
      nothingNew: (when: string) => `Sent ${when} · no cards reviewed since the send before`,
      noCards: (when: string) => `Tried ${when} · the Anki search found no reviewed cards`,
      ankiToJiten: "Anki → jiten",
      picks: "For you",
      lastFailed: (when: string, e: string) => `The send ${when} failed: ${e}`,
      unknown: (n: number) => `Words jiten doesn't have (${n}${n >= 30 ? "+" : ""})`,
      whichCards: "Which cards",
      ankiQuery: "Anki search",
      wordField: "Word field",
      readingField: "Reading field",
      whichCardsSub: "Leave the reading field empty to send words without readings. A new search sends every card it finds again.",
      busy: "The catalog's data is being fetched. Try again in a minute.",
      tasteTidepool: "Learn my taste from Tidepool",
      tasteTidepoolSub: "Reads Tidepool's Japanese log on this PC. Nothing in it leaves your computer.",
      picksLearn: "For you learns from the picks you open, add, read and dismiss.",
      forget: "Forget what it learned",
      forgetConfirm: "Forget what For you learned, and the manga you dismissed?",
      forgotten: "Forgotten. For you starts again from your reading.",
    },
    ja: {
      title: "同期・設定",
      subtitle: "Hachidori・Anki・Matcha端末と本の表示",
      hachidori: "Hachidori辞書",
      hStatus: {
        linked: "連携中",
        standalone: "専用の辞書",
        connecting: "再接続中",
        "link-failed": "未連携",
        error: "エンジンエラー",
        starting: "起動中",
        unsupported: "Windows専用",
        missing: "未設定",
      } as Record<string, string>,
      connection: "接続",
      link: "ブラウザのHachidoriと連携",
      linkSub: "ブラウザにある辞書と設定をそのまま使います",
      own: "Gromit専用のHachidori",
      ownSub: "Gromit Readerに別途辞書をインポートします",
      relayNote: "ブラウザのHachidoriはこのPCのリレーを通じて共有します。Gromit内蔵のリレーか、Anki起動中はHachidori Relayアドオンです。",
      relay: "内蔵リレーを使う",
      relayState: {
        Running: "Ankiアドオン不要 · 127.0.0.1:8771のWebSocket",
        Anki: "Anki起動中のため、Hachidori Relayアドオンが中継します",
        PortBusy: "ポート8771は別のプログラムが使用中です",
        Off: "オフ: 連携にはHachidori Relayアドオン入りのAnkiが必要です",
      } as Record<string, string>,
      hachidoriSettings: "Hachidoriの設定",
      hachidoriSettingsSub: "ルックアップぼかし・カスタム辞書・Ankiテンプレート・テーマ・キーはHachidoriの設定にあります。",
      restart: "Hachidoriを再起動",
      anki: "Anki",
      ankiConnected: "AnkiConnect接続済み",
      ankiOff: "Ankiが起動していません",
      ankiNote: "カードを追加するのはHachidoriです。ポップアップのAnkiボタンはHachidoriで設定したデッキとノートタイプを使います。Gromitはページの画像を追加するだけです。",
      pictureField: "画像フィールド",
      pictureFieldSub: "「ページをカードに追加」で画像を入れるフィールド",
      ankiUrl: "AnkiConnectのアドレス",
      mineShot: "漫画モードで追加したカードにページを添付",
      mineShotSub: "漫画を読みながらHachidoriでカードを追加すると、表示中のページの画像を画像フィールドに入れます",
      beaconOn: "Anki Beaconに接続済みのため、新しいカードをすぐに検出します。",
      beaconOff: "漫画を読んでいる間、数秒ごとにAnkiの新しいカードを確認します。待ち時間をなくすには、Anki Beaconアドオンを入れて、note_addedのURLにこのアドレスを追加してください。",
      beaconError: (e: string) => `Anki Beaconを待ち受けできません：${e}。代わりにAnkiの新しいカードを確認します。`,
      beaconAddress: "Anki Beacon用のアドレス",
      copy: "コピー",
      check: "確認",
      ocr: "OCR",
      ocrBanner: "漫画とスキャンPDFの文字は自動で読み取ります",
      ocrBannerSub: (engine: string) => `${engine}を使用 · 漫画の隣に.mokuroファイルがあればそれを優先`,
      ocrMissing: "OCRモデルは初めて必要になったときにダウンロードします",
      ocrMissingSub: (mb: number) => `Hugging FaceのPP-OCRv6 manga · ${mb} MB · このPCで動作`,
      ocrDownloading: (pct: number) => `OCRモデルをダウンロード中 · ${pct}%`,
      ocrFailed: "OCRモデルをダウンロードできませんでした",
      ocrGet: "今すぐダウンロード",
      ocrRetry: "再試行",
      pdfOnImport: "文字のないPDFを追加時に読み取る",
      spreads: "漫画とPDFを見開きで表示",
      spreadsSub: "本を開いたときのように2ページ並べます。表紙と横長のページは単独で表示します。リーダーのページ表示ボタンでも切り替えられます",
      pdfOnImportSub: "バックグラウンドで読み取るので、そのページに着く頃には辞書を引けます",
      ai: "AI解説",
      claudeOk: "Claude Codeに接続済み",
      claudeOkSub: (v: string) => `このPCのClaude Codeを使用 · ${v}`,
      claudeMissing: "Claude Codeが設定されていません",
      claudeMissingSub: "Claude Codeをインストールしてサインインしてください。解説はそれを通じて行います。",
      explainLine: "行の文法を解説",
      explainLineSub: "読書中に選択して「解説」",
      explainScene: "ここまでのあらすじを解説",
      explainSceneSub: "読んだところまでの内容だけを使うので、ネタバレしません",
      recap: "前回までのあらすじ",
      recapSub: "しばらくぶりに本を開くと、前回読んだところまでの短いあらすじから始まります",
      recapDays: "あらすじを出すまでの日数",
      model: "モデル",
      modelSub: "空欄ならHaiku 5.5（いちばん速くて安い）。defaultと入力するとClaude Codeの既定のモデル",
      reading: "言語と読書",
      uiLanguage: "表示言語",
      look: "外観",
      lookTeatime: "ティータイム",
      lookTeatimeSub: "英国風のくつろいだ居間：壁紙、ニット、粘土のボタン",
      lookAero: "Aero",
      lookAeroSub: "空と丘、ガラス",
      detected: "本の言語と組み方向は自動で判定します",
      detectedSub: "日本語・英語など · 縦書きか横書きかは本ごとに従います",
      goal: "1日の読書目標（分）",
      suggest: "次に読む小説を提案する",
      suggestSub: "ライブラリに、jiten.moe から、読んだ日本語の本に近く、無理なく読める難しさの小説を表示します。jiten.moe にはその本のタイトルが送られます。読書記録はこのPCから出ません",
      unhide: (n: number) => `非表示にした提案（${n}件）を戻す`,
      smart: "スマートダウンロード",
      smartOn: "漫画をすぐ読めるようにしておく",
      smartOnSub: "読んでいる漫画の次の巻と、おすすめの第1巻を、必要になる前にmokuro.moeからダウンロードしておきます。自分で追加した巻はそのままです",
      room: "使う容量",
      gb: (n: number) => `${n} GB`,
      roomSub: "いっぱいになると、Gromitが取得して読み終えた巻から片付けます。メモやハイライトのある巻はあなたのものとして残ります",
      using: (used: string, budget: string) => `${budget}中 ${used}`,
      ready: (n: number) => `${n}巻 準備済み`,
      coming: (n: number) => `${n}巻 ダウンロード中`,
      waiting: (n: number) => `ほかに${n}巻ありますが、容量が足りません`,
      smartCheck: "今すぐ確認",
      smartLooking: "確認中…",
      smartLooked: (ago: string) => `${ago}に確認`,
      noPicks: "おすすめは、Mokuroカタログが提案を取得してから加わります。一度開いてください。",
      nothingYet: "まだ取得するものはありません。Mokuroカタログの巻を読むと、次の巻が続きます。",
      why: { reading: "読書中", next: "次巻", pick: "おすすめ", earlier: "以前の分", finished: "読了" } as Record<string, string>,
      queued: "待機中",
      failed: "失敗",
      kept: (n: number) => `保存中の巻（${n}）`,
      matcha: "Matcha端末",
      server: "同期サーバー",
      user: "ユーザー名",
      password: "パスワード",
      signIn: "サインイン",
      signingIn: "サインイン中…",
      signedInAs: (user: string, server: string) => `${server}に${user}としてサインイン中`,
      signOut: "サインアウト",
      matching: "本の照合方法",
      byName: "ファイル名で（Matchaの既定）",
      byContent: "ファイルの内容で（バイナリ、KOReaderの部分MD5）",
      matchingSub: "端末のDocument Matchingと同じものを選んでください。",
      paired: "端末",
      syncedBooks: (ago: string, n: number) => `${ago}に同期 · ${n}冊`,
      noDevices: "ここにある本を同期した端末はまだありません。",
      whatToSync: "同期する内容",
      positions: "読書位置（最も進んだ位置のバッジ）",
      insights: "読書記録: 時間・連続日数・読了",
      syncNow: "今すぐ同期",
      syncing: "同期中…",
      upToDate: "最新の状態",
      lastSynced: (ago: string) => `最終同期 ${ago}`,
      pairHelp: "端末を追加するには、端末でSettings → Connectivity → CrossPoint Syncを開き、同じサーバーとアカウントでサインインしてください。",
      vn: "VNモード",
      background: "背景",
      bgBook: "本の挿絵",
      bgFolder: "写真フォルダー",
      bgPerBook: "本ごとに1枚",
      linesPerScene: "背景を切り替えるまでの行数",
      linesPerSceneSub: "ビジュアルノベルのように場面をしばらく保ちます",
      photoFolder: "写真フォルダー",
      musicFolder: "音楽フォルダー · VNモードと漫画",
      browse: "参照",
      speed: "自動送りの速さ",
      cpm: (n: number) => `毎分${n}字`,
      countVn: "VNモードの読書を記録に含める",
      about: "バージョンと更新",
      version: (v: string) => `Gromit Reader ${v}`,
      checkNow: "更新を確認",
      checking: "確認中…",
      newest: "最新バージョンです",
      updateReady: (v: string) => `バージョン${v}を利用できます`,
      install: "インストールして再起動",
      installing: (pct: number) => `ダウンロード中 · ${pct}%`,
      updateFailed: "更新を確認できませんでした",
      autoCheck: "起動時に確認する",
      autoCheckSub: "新しいバージョンはGitHub Releasesから取得し、Gromitの署名鍵で検証します",
      tidepoolSub: "読んでいる本をTidepoolに伝えます",
      windowTitle: "ウィンドウ名に本のタイトルを入れる",
      windowTitleSub: "例:「吾輩は猫である — Gromit Reader」",
      logPages: "読んだページをすべて記録",
      logPagesSub: "本・ページ・本文・時間を、Tidepoolが読めるローカルのデータベースに保存します。読書記録でも使います。",
      logFile: "読書ログのファイル",
      show: "フォルダーで表示",
      jitenSub: "カタログの各漫画の難しさ・既知語の割合と「おすすめ」に使います。",
      jitenKey: "APIキー",
      jitenKeySub: "jiten.moeの設定 → APIで作成できます。jiten.moeにだけ送ります。",
      noKey: "キー未設定",
      keyOk: "接続済み",
      known: (n: string) => `jitenが知っているあなたの単語: ${n}語`,
      knownSub: (young: string, mature: string, mastered: string, when: string) => `学習中 ${young} · 定着 ${mature} · 習得 ${mastered} · 既知語率の計算: ${when}`,
      countAgain: "再計算",
      countQueued: "jitenが既知語率を計算し直しています。数分でカタログに反映されます。",
      ankiSync: "Ankiの単語を毎週jitenに送る",
      ankiSyncSub: "復習済みのカードだけ送ります。jitenは最後に学習した側の記録を残すので、何度送っても失われません。",
      sendNow: "今すぐ送る",
      step: {
        anki: (d: string, n: string) => `Ankiからカードを読み込み中 · ${d} / ${n}`,
        send: (d: string, n: string) => `jitenに送信中 · ${d} / ${n}`,
        coverage: () => "jitenが既知語率を計算し直しています…",
      } as Record<string, (d: string, n: string) => string>,
      lastSent: (when: string, words: string, imported: string, updated: string, skipped: string) =>
        `${when}に送信 · ${words}語(新規 ${imported}・更新 ${updated}・スキップ ${skipped})`,
      nothingNew: (when: string) => `${when}に送信 · 前回から復習したカードはありません`,
      noCards: (when: string) => `${when}に確認 · Ankiの検索で復習済みのカードが見つかりませんでした`,
      ankiToJiten: "Anki → jiten",
      picks: "おすすめ",
      lastFailed: (when: string, e: string) => `${when}の送信に失敗しました: ${e}`,
      unknown: (n: number) => `jitenにない単語(${n}${n >= 30 ? "+" : ""})`,
      whichCards: "送るカード",
      ankiQuery: "Ankiの検索",
      wordField: "単語のフィールド",
      readingField: "読みのフィールド",
      whichCardsSub: "読みのフィールドを空にすると、読みなしで送ります。検索を変えると、見つかったカードをすべて送り直します。",
      busy: "カタログのデータを取得中です。少し待ってからもう一度お試しください。",
      tasteTidepool: "Tidepoolの記録から好みを学ぶ",
      tasteTidepoolSub: "このPCにあるTidepoolの日本語ログを読むだけで、外には送りません。",
      picksLearn: "「おすすめ」は、開いた・追加した・読んだ・興味なしにした作品から学びます。",
      forget: "学んだことを消す",
      forgetConfirm: "「おすすめ」が学んだことと、興味なしにした作品を消しますか?",
      forgotten: "消しました。「おすすめ」は読書記録から学び直します。",
    },
  });

  let claude = $state<{ available: boolean; version: string; detail: string } | null>(null);
  let relayState = $state<string>("Off");
  let mining = $state<MiningStatus | null>(null);
  let ocr = $state<OcrStatus | null>(null);

  async function getOcrModel() {
    await ensureOcrModel((s) => (ocr = s)).catch(() => false);
    ocr = await api.ocrStatus().catch(() => ocr);
  }
  let logPath = $state("");
  let server = $state("");
  let user = $state("");
  let password = $state("");
  let signing = $state(false);
  let signError = $state("");
  let now = $state(Date.now());

  const hState = $derived.by(() => {
    const h = status.hachidori;
    if (!h) return "starting";
    if (!h.supported) return "unsupported";
    if (!h.prepared) return "missing";
    return h.status?.state ?? "starting";
  });

  function set<K extends keyof Settings>(key: K) {
    return (value: Settings[K]) => setSetting(key, value);
  }

  async function setLink(link: boolean) {
    await setSetting("hachidori.link", link);
    await api.hachidoriStart().catch(() => {});
    await refreshHachidori();
  }

  async function signIn() {
    signing = true;
    signError = "";
    try {
      await api.syncLogin(server, user, password);
      password = "";
      await reloadSettings();
      await syncNow();
    } catch (e) {
      signError = String(e);
    } finally {
      signing = false;
    }
  }

  async function signOut() {
    await api.syncLogout();
    await reloadSettings();
  }

  async function pickFolder(key: "vn.photoFolder" | "vn.musicFolder") {
    const picked = await open({ directory: true, defaultPath: settings[key] || undefined });
    if (typeof picked === "string") setSetting(key, picked);
  }

  // ---- jiten.moe -----------------------------------------------------------

  let recs = $state<RecsStatus | null>(null);
  let account = $state<JitenAccount | null>(null);
  let accountError = $state("");
  let jitenNote = $state("");
  let recsTimer: ReturnType<typeof setTimeout> | undefined;
  const count = (n: number) => n.toLocaleString(i18n.lang === "ja" ? "ja-JP" : "en-GB");
  const hasKey = $derived(settings["jiten.key"].trim() !== "");
  /** Sending to jiten is one step of the catalog's background fetch, which may be busy with others. */
  const sending = $derived(!!recs?.job.running && ["anki", "send", "coverage"].includes(recs.job.step));

  async function loadJiten() {
    recs = await api.recsStatus().catch(() => recs);
    if (!hasKey) {
      account = null;
      accountError = "";
      return;
    }
    try {
      account = await api.jitenAccount();
      accountError = "";
    } catch (e) {
      account = null;
      accountError = String(e);
    }
  }

  /** Follows the background fetch until it ends. */
  function followRecs() {
    clearTimeout(recsTimer);
    recsTimer = setTimeout(async () => {
      recs = await api.recsStatus().catch(() => recs);
      if (recs?.job.running) followRecs();
      else void loadJiten();
    }, 1_500);
  }

  async function setJitenKey(key: string) {
    if (key.trim() === settings["jiten.key"].trim()) return;
    await setSetting("jiten.key", key.trim());
    jitenNote = "";
    await loadJiten();
    // Your coverage, your jiten list and the picks all come with the key.
    if (hasKey) await api.recsRefresh(true).then(followRecs).catch(() => {});
  }

  async function sendToJiten() {
    jitenNote = "";
    try {
      const r = await api.recsRefresh(false, true);
      if (!r.started) jitenNote = t.s.busy;
      recs = await api.recsStatus().catch(() => recs);
      followRecs();
    } catch (e) {
      jitenNote = String(e);
    }
  }

  async function countAgain() {
    try {
      await api.jitenRefreshCoverage();
      jitenNote = t.s.countQueued;
    } catch (e) {
      jitenNote = String(e);
    }
  }

  async function forgetPicks() {
    if (!confirm(t.s.forgetConfirm)) return;
    await api.recsReset().catch(() => {});
    jitenNote = t.s.forgotten;
  }

  // ---- smart downloads ---------------------------------------------------------

  let smart = $state<SmartStatus | null>(null);
  /** The room's choices, in GB. */
  const ROOM_STEPS = [1, 2, 3, 5, 10, 15, 20, 30, 50, 75, 100, 200];
  const roomStep = $derived.by(() => {
    const gb = settings["smart.gb"];
    let best = 0;
    ROOM_STEPS.forEach((s, i) => {
      if (Math.abs(s - gb) < Math.abs(ROOM_STEPS[best] - gb)) best = i;
    });
    return best;
  });
  const smartItems = $derived(smart?.on ? (smart.report?.items ?? []) : []);
  const smartReady = $derived(smartItems.filter((i) => i.here));
  const smartReadyBytes = $derived(smartReady.reduce((sum, i) => sum + i.bytes, 0));
  const smartBudget = $derived(smart?.report?.budget ?? settings["smart.gb"] * 1024 ** 3);
  const share = (bytes: number) => `${Math.min(100, (bytes / Math.max(1, smartBudget)) * 100)}%`;

  /** 820 MB, 3.4 GB (as Explorer counts them). */
  function size(bytes: number): string {
    return bytes >= 1024 ** 3 ? `${(bytes / 1024 ** 3).toFixed(1)} GB` : `${Math.max(1, Math.round(bytes / 1024 ** 2))} MB`;
  }

  /** A volume's state: ready, or how its download is going. */
  function smartState(i: SmartItem): string {
    if (i.here) return "";
    if (i.job?.state === "downloading") return `${i.job.total ? Math.floor((i.job.done / i.job.total) * 100) : 0}%`;
    if (i.job?.state === "failed") return t.s.failed;
    return t.s.queued;
  }

  function loadSmart() {
    if (!settings["smart.on"]) {
      smart = null;
      return;
    }
    api.smartStatus().then((s) => (smart = s)).catch(() => {});
  }

  async function setSmart(key: "smart.on" | "smart.gb", value: boolean | number) {
    await setSetting(key, value as never);
    loadSmart();
  }

  /** When "Check now" was pressed: it's looking until a run newer than that reports. */
  let checkedAt = $state(0);
  const looking = $derived(!!smart?.running || (checkedAt > 0 && (smart?.report?.ranAt ?? 0) < checkedAt));

  async function checkSmart() {
    checkedAt = Date.now();
    await api.smartRun().catch(() => {});
  }

  /** A change to which cards go: the next send takes all of them. */
  function setCards(key: "jiten.ankiQuery" | "jiten.wordField" | "jiten.readingField", value: string, fallback: string) {
    const v = value.trim();
    void setSetting(key, v || fallback);
  }

  onMount(() => {
    loadVersion();
    setDocumentTitle("");
    refreshHachidori();
    refreshAnki();
    if (syncConfigured()) refreshDevices();
    server = settings["sync.server"];
    user = settings["sync.user"];
    api.claudeStatus().then((c) => (claude = c)).catch(() => {});
    api.ocrStatus().then((o) => (ocr = o)).catch(() => {});
    api.readingLogPath().then((p) => (logPath = p)).catch(() => {});
    void loadJiten().then(() => {
      if (recs?.job.running) followRecs();
    });
    const pollRelay = () => {
      api.relayStatus().then((s) => (relayState = s)).catch(() => {});
      api.miningStatus().then((s) => (mining = s)).catch(() => {});
    };
    pollRelay();
    loadSmart();
    const timer = setInterval(() => {
      now = Date.now();
      pollRelay();
      loadSmart();
    }, 3_000);
    return () => {
      clearInterval(timer);
      clearTimeout(recsTimer);
    };
  });
</script>

<Page current="settings">
  <section class="panel head">
    <h1>{t.s.title}</h1>
    <p>{t.s.subtitle}</p>
  </section>

  <div class="columns">
    <div class="column">
      <Section id="s-hachidori" title={t.s.hachidori} color="blue" icon="book-open">
        {#snippet aside()}
          <span class="pill {hachidoriTone(status.hachidori)}">{t.s.hStatus[hState] ?? hState}</span>
        {/snippet}
        {#if status.hachidori?.status?.detail && hState !== "standalone"}<p class="hint mono">{status.hachidori?.status?.detail}</p>{/if}
        <fieldset>
          <legend class="eyebrow">{t.s.connection}</legend>
          <Choice
            name="hachidori-link"
            value={settings["hachidori.link"] ? "link" : "own"}
            options={[
              { value: "link", label: t.s.link, sub: t.s.linkSub },
              { value: "own", label: t.s.own, sub: t.s.ownSub },
            ]}
            onchange={(v) => setLink(v === "link")}
          />
        </fieldset>
        <p class="hint">{t.s.relayNote}</p>
        {#if settings["hachidori.link"]}
          <Switch
            checked={settings["hachidori.relay"]}
            label={t.s.relay}
            sub={t.s.relayState[settings["hachidori.relay"] ? relayState : "Off"]}
            onchange={(v) => setSetting("hachidori.relay", v)}
          />
        {/if}
        <div class="divider row">
          <span class="grow hint">{t.s.hachidoriSettingsSub}</span>
          <button type="button" class="gel toggle" onclick={() => api.openHachidoriSettings().catch((e) => alert(String(e)))}>{t.s.hachidoriSettings}</button>
          <button type="button" class="gel toggle" onclick={() => api.hachidoriStart().finally(refreshHachidori)}>{t.s.restart}</button>
        </div>
      </Section>

      <Section id="s-anki" title={t.s.anki} color="lime" icon="cards">
        {#snippet aside()}
          <span class="inline"><span class="led" class:stale={!status.anki?.available}></span>{status.anki?.available ? t.s.ankiConnected : t.s.ankiOff}</span>
        {/snippet}
        <p class="hint">{t.s.ankiNote}</p>
        <div class="row">
          <label class="field grow">
            {t.s.pictureField}
            <input value={settings["anki.pictureField"]} onchange={(e) => setSetting("anki.pictureField", e.currentTarget.value.trim() || "Picture")} />
          </label>
          <label class="field grow">
            {t.s.ankiUrl}
            <input value={settings["anki.url"]} onchange={(e) => setSetting("anki.url", e.currentTarget.value.trim() || "http://127.0.0.1:8765").then(refreshAnki)} />
          </label>
        </div>
        <p class="hint">{t.s.pictureFieldSub}</p>
        <Switch checked={settings["anki.mineScreenshot"]} label={t.s.mineShot} sub={t.s.mineShotSub} onchange={set("anki.mineScreenshot")} />
        {#if settings["anki.mineScreenshot"] && mining}
          {#if mining.beacon}
            <p class="hint"><span class="led"></span> {t.s.beaconOn}</p>
          {:else if mining.listenError}
            <p class="hint">{t.s.beaconError(mining.listenError)}</p>
          {:else}
            <p class="hint">{t.s.beaconOff}</p>
            <div class="row">
              <label class="field grow">{t.s.beaconAddress}<input class="mono" readonly value={mining.address} /></label>
              <button type="button" class="gel toggle browse" onclick={() => navigator.clipboard.writeText(mining!.address).catch(() => {})}>{t.s.copy}</button>
            </div>
          {/if}
        {/if}
      </Section>

      <Section id="s-jiten" title="jiten.moe" color="violet" icon="star">
        {#snippet aside()}
          <span class="inline"><span class="led" class:stale={!account}></span>{account ? t.s.keyOk : t.s.noKey}</span>
        {/snippet}
        <p class="hint">{t.s.jitenSub}</p>
        <label class="field">
          {t.s.jitenKey}
          <input type="password" autocomplete="off" spellcheck="false" value={settings["jiten.key"]} onchange={(e) => setJitenKey(e.currentTarget.value)} />
        </label>
        <p class="hint">{t.s.jitenKeySub}</p>
        {#if accountError}<p class="err" role="alert">{accountError}</p>{/if}
        {#if account}
          <div class="banner">
            <Icon name="check" size={18} stroke="#2a8c10" />
            <span class="grow">
              <b>{t.s.known(count(account.young + account.mature + account.mastered))}</b>
              <small>
                {t.s.knownSub(
                  count(account.young),
                  count(account.mature),
                  count(account.mastered),
                  account.coverageRefreshedAt ? ago(Date.parse(account.coverageRefreshedAt), now) : "—",
                )}
              </small>
            </span>
            <button type="button" class="gel toggle small" onclick={countAgain}>{t.s.countAgain}</button>
          </div>
        {/if}

        <fieldset class="divider">
          <legend class="eyebrow">{t.s.ankiToJiten}</legend>
          <Switch checked={settings["jiten.ankiSync"]} label={t.s.ankiSync} sub={t.s.ankiSyncSub} onchange={set("jiten.ankiSync")} />
          {#if sending && recs}
            <p class="hint" aria-live="polite">{t.s.step[recs.job.step](count(recs.job.done), count(recs.job.total))}</p>
          {:else if recs?.anki.last}
            {@const last = recs.anki.last}
            {#if last.error}
              <p class="err">{t.s.lastFailed(ago(last.at, now), last.error)}</p>
            {:else if last.cards === 0}
              <p class="hint">{last.full ? t.s.noCards(ago(last.at, now)) : t.s.nothingNew(ago(last.at, now))}</p>
            {:else}
              <p class="hint">{t.s.lastSent(ago(last.at, now), count(last.words), count(last.imported), count(last.updated), count(last.skipped))}</p>
              {#if last.unknown.length}
                <details class="hint">
                  <summary>{t.s.unknown(last.unknown.length)}</summary>
                  <span lang="ja">{last.unknown.join("、")}</span>
                </details>
              {/if}
            {/if}
          {/if}
          <details class="cards">
            <summary class="hint">{t.s.whichCards}</summary>
            <label class="field">
              {t.s.ankiQuery}
              <input class="mono" spellcheck="false" value={settings["jiten.ankiQuery"]} onchange={(e) => setCards("jiten.ankiQuery", e.currentTarget.value, "Expression:_* -is:new -is:suspended")} />
            </label>
            <div class="row">
              <label class="field grow">{t.s.wordField}<input value={settings["jiten.wordField"]} onchange={(e) => setCards("jiten.wordField", e.currentTarget.value, "Expression")} /></label>
              <label class="field grow">{t.s.readingField}<input value={settings["jiten.readingField"]} onchange={(e) => setCards("jiten.readingField", e.currentTarget.value, "")} /></label>
            </div>
            <p class="hint">{t.s.whichCardsSub}</p>
          </details>
          <div class="row">
            <span class="grow"></span>
            <button type="button" class="gel toggle" disabled={!hasKey || sending} onclick={sendToJiten}><Icon name="sync" size={16} />{t.s.sendNow}</button>
          </div>
        </fieldset>

        <fieldset class="divider">
          <legend class="eyebrow">{t.s.picks}</legend>
          <Switch checked={settings["recs.tidepool"]} label={t.s.tasteTidepool} sub={t.s.tasteTidepoolSub} onchange={set("recs.tidepool")} />
          <div class="row">
            <span class="grow hint">{t.s.picksLearn}</span>
            <button type="button" class="gel toggle small" onclick={forgetPicks}>{t.s.forget}</button>
          </div>
        </fieldset>
        {#if jitenNote}<p class="hint" role="status">{jitenNote}</p>{/if}
      </Section>

      <Section id="s-ocr" title={t.s.ocr} color="teal" icon="scan">
        <div class="banner" class:warn={ocr && !ocr.available}>
          <Icon name={ocr?.available ? "check" : "eye"} size={18} stroke={ocr?.available ? "#2a8c10" : "#a06d00"} />
          <span>
            {#if !ocr || ocr.available}
              <b>{t.s.ocrBanner}</b>
              <small>{ocr ? t.s.ocrBannerSub(ocr.engine) : ""}</small>
            {:else if ocr.download.running}
              <b>{t.s.ocrDownloading(downloadPercent(ocr))}</b>
              <small>{t.s.ocrMissingSub(Math.round(ocr.size / 1e6))}</small>
            {:else if ocr.download.error}
              <b>{t.s.ocrFailed}</b>
              <small>{ocr.download.error}</small>
            {:else}
              <b>{t.s.ocrMissing}</b>
              <small>{t.s.ocrMissingSub(Math.round(ocr.size / 1e6))}</small>
            {/if}
          </span>
          {#if ocr && !ocr.available && !ocr.download.running}
            <button type="button" class="gel small" onclick={getOcrModel}>{ocr.download.error ? t.s.ocrRetry : t.s.ocrGet}</button>
          {/if}
        </div>
        <Switch checked={settings["ocr.pdfOnImport"]} label={t.s.pdfOnImport} sub={t.s.pdfOnImportSub} onchange={set("ocr.pdfOnImport")} />
      </Section>

      <Section id="s-ai" title={t.s.ai} color="violet" icon="sparkles">
        <div class="banner" class:warn={claude && !claude.available}>
          <span class="led" class:stale={!claude?.available}></span>
          <span>
            <b>{claude?.available ? t.s.claudeOk : claude ? t.s.claudeMissing : "…"}</b>
            <small>{claude?.available ? t.s.claudeOkSub(claude.version) : claude ? t.s.claudeMissingSub : ""}</small>
          </span>
        </div>
        <Switch checked={settings["claude.line"]} label={t.s.explainLine} sub={t.s.explainLineSub} onchange={set("claude.line")} />
        <Switch checked={settings["claude.scene"]} label={t.s.explainScene} sub={t.s.explainSceneSub} onchange={set("claude.scene")} />
        <Switch checked={settings["claude.recap"]} label={t.s.recap} sub={t.s.recapSub} onchange={set("claude.recap")} />
        {#if settings["claude.recap"]}
          <div class="row">
            <span class="grow"><b>{t.s.recapDays}</b></span>
            <input class="num" type="number" min="1" max="365" aria-label={t.s.recapDays} value={settings["claude.recapDays"]} onchange={(e) => setSetting("claude.recapDays", Math.max(1, Math.min(365, Math.round(Number(e.currentTarget.value)) || 7)))} />
          </div>
        {/if}
        <label class="field">
          {t.s.model}
          <input value={settings["claude.model"]} placeholder="claude-haiku-5-5" onchange={(e) => setSetting("claude.model", e.currentTarget.value.trim())} />
        </label>
        <p class="hint">{t.s.modelSub}</p>
      </Section>
    </div>

    <div class="column">
      <Section id="s-look" title={t.s.look} color="amber" icon="eye">
        <Choice
          name="ui-theme"
          value={settings["ui.theme"]}
          options={[
            { value: "teatime", label: t.s.lookTeatime, sub: t.s.lookTeatimeSub },
            { value: "aero", label: t.s.lookAero, sub: t.s.lookAeroSub },
          ]}
          onchange={(v) => setSetting("ui.theme", v)}
        />
      </Section>

      <Section id="s-reading" title={t.s.reading} color="amber" icon="glyphs">
        <fieldset>
          <legend class="eyebrow">{t.s.uiLanguage}</legend>
          <Choice
            name="ui-lang"
            value={i18n.lang}
            options={[
              { value: "en", label: "English" },
              { value: "ja", label: "日本語", lang: "ja" },
            ]}
            onchange={(v) => setSetting("ui.lang", v)}
          />
        </fieldset>
        <div class="banner">
          <Icon name="check" size={18} stroke="#2a8c10" />
          <span><b>{t.s.detected}</b><small>{t.s.detectedSub}</small></span>
        </div>
        <Switch checked={settings["manga.spread"]} label={t.s.spreads} sub={t.s.spreadsSub} onchange={set("manga.spread")} />
        <Switch checked={settings["suggest.books"]} label={t.s.suggest} sub={t.s.suggestSub} onchange={set("suggest.books")} />
        {#if settings["suggest.books"] && settings["suggest.hidden"].length}
          <button type="button" class="gel small silver unhide" onclick={() => setSetting("suggest.hidden", [])}>{t.s.unhide(settings["suggest.hidden"].length)}</button>
        {/if}
        <label class="field">
          {t.s.goal}
          <input type="number" min="5" max="600" value={settings["insights.dailyGoalMin"]} onchange={(e) => setSetting("insights.dailyGoalMin", Math.max(5, Math.min(600, Number(e.currentTarget.value) || 60)))} />
        </label>
      </Section>

      <Section id="s-smart" title={t.s.smart} color="blue" icon="download">
        <Switch checked={settings["smart.on"]} label={t.s.smartOn} sub={t.s.smartOnSub} onchange={(v) => setSmart("smart.on", v)} />
        {#if settings["smart.on"]}
          <label class="field">
            <span class="spread"><span>{t.s.room}</span><span class="value">{t.s.gb(settings["smart.gb"])}</span></span>
            <input
              type="range"
              min="0"
              max={ROOM_STEPS.length - 1}
              step="1"
              value={roomStep}
              oninput={(e) => (settings["smart.gb"] = ROOM_STEPS[Number(e.currentTarget.value)])}
              onchange={(e) => setSmart("smart.gb", ROOM_STEPS[Number(e.currentTarget.value)])}
            />
          </label>
          <p class="hint">{t.s.roomSub}</p>
          {#if smart?.report}
            {@const report = smart.report}
            <div class="divider">
              <div class="meter" aria-hidden="true">
                <span class="planned" style:width={share(report.planned)}></span>
                <span class="ready" style:width={share(smartReadyBytes)}></span>
              </div>
              <div class="spread hint">
                <span>
                  {t.s.ready(smartReady.length)}{#if smartItems.length > smartReady.length}&nbsp;· {t.s.coming(smartItems.length - smartReady.length)}{/if}
                </span>
                <span>{t.s.using(size(smartReadyBytes), t.s.gb(settings["smart.gb"]))}</span>
              </div>
            </div>
            {#if report.error}<p class="err" role="alert">{report.error}</p>{/if}
            {#if report.waiting > 0}<p class="hint">{t.s.waiting(report.waiting)}</p>{/if}
            {#if smartItems.length === 0 && !report.error}<p class="hint">{t.s.nothingYet}</p>{/if}
            {#if !report.picksReady}<p class="hint">{t.s.noPicks}</p>{/if}
            {#if smartItems.length}
              <details class="kept">
                <summary class="hint">{t.s.kept(smartItems.length)}</summary>
                <ul>
                  {#each smartItems as i (i.series + "\u0000" + i.volume)}
                    <li>
                      <span class="grow" lang="ja">{i.title}</span>
                      <span class="why {i.why}">{t.s.why[i.why] ?? i.why}</span>
                      <small>{size(i.bytes)}</small>
                      {#if !i.here}<small class="state">{smartState(i)}</small>{/if}
                    </li>
                  {/each}
                </ul>
              </details>
            {/if}
          {/if}
          <div class="row">
            <span class="grow hint">{looking ? t.s.smartLooking : smart?.report ? t.s.smartLooked(ago(smart.report.ranAt, now)) : ""}</span>
            <button type="button" class="gel toggle small" disabled={looking} onclick={checkSmart}><Icon name="sync" size={16} />{t.s.smartCheck}</button>
          </div>
        {/if}
      </Section>

      <Section id="s-matcha" title={t.s.matcha} color="lime" icon="ereader">
        {#if syncConfigured()}
          <div class="banner">
            <span class="led"></span>
            <span class="grow">
              <b>{t.s.signedInAs(settings["sync.user"], settings["sync.server"] || "sync.crosspointreader.com")}</b>
              <small>{settings["sync.lastAt"] ? t.s.lastSynced(ago(settings["sync.lastAt"], now)) : ""}</small>
            </span>
            <button type="button" class="gel toggle small" onclick={signOut}>{t.s.signOut}</button>
          </div>
        {:else}
          <label class="field">
            {t.s.server}
            <input bind:value={server} placeholder="https://sync.crosspointreader.com" />
          </label>
          <div class="row">
            <label class="field grow">{t.s.user}<input bind:value={user} autocomplete="username" /></label>
            <label class="field grow">{t.s.password}<input type="password" bind:value={password} autocomplete="current-password" /></label>
          </div>
          {#if signError}<p class="err" role="alert">{signError}</p>{/if}
          <button type="button" class="gel" disabled={signing || !user || !password} onclick={signIn}>{signing ? t.s.signingIn : t.s.signIn}</button>
        {/if}
        <label class="field">
          {t.s.matching}
          <select value={settings["sync.matching"]} onchange={(e) => setSetting("sync.matching", e.currentTarget.value === "binary" ? "binary" : "filename")}>
            <option value="filename">{t.s.byName}</option>
            <option value="binary">{t.s.byContent}</option>
          </select>
        </label>
        <p class="hint">{t.s.matchingSub}</p>
        {#if syncConfigured()}
          <div class="divider">
            <span class="eyebrow">{t.s.paired}</span>
            {#each deviceSummaries(status.devices) as d (d.device)}
              <div class="device">
                <span class="led" class:stale={now - d.at > 86_400_000}></span>
                <span><b>{d.device}</b><small>{t.s.syncedBooks(ago(d.at, now), d.books)}</small></span>
              </div>
            {:else}
              <p class="hint">{t.s.noDevices}</p>
            {/each}
          </div>
          <fieldset class="divider">
            <legend class="eyebrow">{t.s.whatToSync}</legend>
            <Switch checked={settings["sync.positions"]} label={t.s.positions} onchange={set("sync.positions")} />
            <Switch checked={settings["sync.insights"]} label={t.s.insights} onchange={set("sync.insights")} />
          </fieldset>
          {#if status.sync.state === "error"}<p class="err" role="alert">{status.sync.error}</p>{/if}
          <button type="button" class="gel" disabled={status.sync.state === "syncing"} onclick={syncNow}>
            <Icon name="sync" size={16} />
            {status.sync.state === "syncing" ? t.s.syncing : status.sync.state === "done" ? t.s.upToDate : t.s.syncNow}
          </button>
        {/if}
        <p class="hint">{t.s.pairHelp}</p>
      </Section>

      <Section id="s-vn" title={t.s.vn} color="navy" icon="bubble">
        <fieldset>
          <legend class="eyebrow">{t.s.background}</legend>
          <Choice
            name="vn-bg"
            value={settings["vn.background"]}
            options={[
              { value: "book", label: t.s.bgBook },
              { value: "folder", label: t.s.bgFolder },
              { value: "perbook", label: t.s.bgPerBook },
            ]}
            onchange={set("vn.background")}
          />
        </fieldset>
        <div class="row">
          <span class="grow"><b>{t.s.linesPerScene}</b><br /><small class="hint">{t.s.linesPerSceneSub}</small></span>
          <input class="num" type="number" min="1" max="200" aria-label={t.s.linesPerScene} value={settings["vn.linesPerScene"]} onchange={(e) => setSetting("vn.linesPerScene", Math.max(1, Math.min(200, Number(e.currentTarget.value) || 10)))} />
        </div>
        <div class="row">
          <label class="field grow">{t.s.photoFolder}<input value={settings["vn.photoFolder"]} onchange={(e) => setSetting("vn.photoFolder", e.currentTarget.value.trim())} /></label>
          <button type="button" class="gel toggle browse" onclick={() => pickFolder("vn.photoFolder")}><Icon name="folder" size={16} />{t.s.browse}</button>
        </div>
        <div class="row">
          <label class="field grow">{t.s.musicFolder}<input value={settings["vn.musicFolder"]} onchange={(e) => setSetting("vn.musicFolder", e.currentTarget.value.trim())} /></label>
          <button type="button" class="gel toggle browse" onclick={() => pickFolder("vn.musicFolder")}><Icon name="music" size={16} />{t.s.browse}</button>
        </div>
        <label class="field">
          <span class="spread"><span>{t.s.speed}</span><span class="value">{t.s.cpm(settings["vn.speed"])}</span></span>
          <input type="range" min="200" max="1200" step="50" value={settings["vn.speed"]} oninput={(e) => (settings["vn.speed"] = Number(e.currentTarget.value))} onchange={(e) => setSetting("vn.speed", Number(e.currentTarget.value))} />
        </label>
        <Switch checked={settings["vn.countInInsights"]} label={t.s.countVn} onchange={set("vn.countInInsights")} />
      </Section>

      <Section id="s-tidepool" title="Tidepool" color="teal" icon="waves">
        <p class="hint">{t.s.tidepoolSub}</p>
        <Switch checked={settings["tidepool.windowTitle"]} label={t.s.windowTitle} sub={t.s.windowTitleSub} onchange={set("tidepool.windowTitle")} />
        <Switch checked={settings["tidepool.log"]} label={t.s.logPages} sub={t.s.logPagesSub} onchange={set("tidepool.log")} />
        <div class="row">
          <label class="field grow">{t.s.logFile}<input readonly value={logPath} /></label>
          <button type="button" class="gel toggle browse" disabled={!logPath} onclick={() => revealItemInDir(logPath).catch(() => {})}><Icon name="folder" size={16} />{t.s.show}</button>
        </div>
      </Section>

      <Section id="s-about" title={t.s.about} color="silver" icon="download">
        <div class="banner" class:warn={!!updates.error}>
          <Icon name={updates.available ? "download" : updates.error ? "eye" : "check"} size={18} stroke={updates.error ? "#a06d00" : "#2a8c10"} />
          <span>
            <b>{t.s.version(updates.current || "…")}</b>
            <small>
              {#if updates.installing}{t.s.installing(Math.round(updates.progress * 100))}
              {:else if updates.checking}{t.s.checking}
              {:else if updates.available}{t.s.updateReady(updates.available.version)}
              {:else if updates.error}{t.s.updateFailed} · {updates.error}
              {:else if updates.checkedAt}{t.s.newest}{/if}
            </small>
          </span>
          {#if updates.available}
            <button type="button" class="gel green small" disabled={updates.installing} onclick={installUpdate}>{t.s.install}</button>
          {:else}
            <button type="button" class="gel small" disabled={updates.checking} onclick={checkForUpdates}>{t.s.checkNow}</button>
          {/if}
        </div>
        {#if updates.available?.notes}<p class="hint notes">{updates.available.notes}</p>{/if}
        <Switch checked={settings["updates.check"]} label={t.s.autoCheck} sub={t.s.autoCheckSub} onchange={set("updates.check")} />
      </Section>
    </div>
  </div>
</Page>

<style>
  .unhide {
    align-self: flex-start;
  }
  .head h1 {
    margin: 0;
    font-size: 26px;
    font-weight: 700;
  }
  .head p {
    margin: 2px 0 0;
    font-size: 13px;
    color: #31506a;
  }
  .columns {
    display: flex;
    flex-wrap: wrap;
    align-items: flex-start;
    gap: 16px;
  }
  .column {
    flex: 1 1 420px;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 16px;
  }
  .pill {
    display: inline-flex;
    align-items: center;
    height: 28px;
    padding: 0 12px;
    border-radius: 999px;
    font-size: 12.5px;
    font-weight: 700;
    color: #183f0a;
    background: linear-gradient(180deg, #f7fff0, #ddf6c8);
    border: 1px solid #8fcf6a;
  }
  .pill.wait {
    color: #5a3d00;
    background: linear-gradient(180deg, #fffbea, #fdeec2);
    border-color: #e5c66b;
  }
  .pill.bad {
    color: #7a1f0c;
    background: linear-gradient(180deg, #fff1ed, #fbd5ca);
    border-color: #e59a85;
  }
  .inline {
    display: inline-flex;
    align-items: center;
    gap: 8px;
    font-size: 12.5px;
    font-weight: 600;
  }
  .mono {
    font-family: "Cascadia Mono", Consolas, monospace;
    font-size: 11.5px;
    overflow-wrap: anywhere;
  }
  .err {
    margin: 0;
    font-size: 12.5px;
    color: #7a1f0c;
  }
  .device {
    display: flex;
    align-items: center;
    gap: 10px;
    margin-top: 8px;
    padding: 8px 12px;
    border-radius: 12px;
    background: rgba(255, 255, 255, 0.7);
  }
  .device span:last-child {
    display: flex;
    flex-direction: column;
    line-height: 1.3;
  }
  .device small {
    font-size: 12px;
    color: #31506a;
  }
  .num {
    width: 84px;
    height: 44px;
    padding: 0 10px;
    border-radius: 10px;
    border: 1px solid #9cc8e4;
    background: linear-gradient(180deg, #ffffff, #f2f9fd);
    font: inherit;
  }
  .browse {
    align-self: flex-end;
    height: 44px;
  }
  .spread {
    display: flex;
    justify-content: space-between;
  }
  .value {
    color: var(--ink);
  }
  input[type="range"] {
    width: 100%;
    height: 44px;
  }
  details summary {
    cursor: pointer;
  }
  .cards > :not(summary) {
    margin-top: 8px;
  }
  /* Smart downloads: the room, what's here and what's on its way. */
  .meter {
    position: relative;
    height: 10px;
    margin-bottom: 6px;
    border-radius: 999px;
    background: #d3e4ee;
    overflow: hidden;
  }
  .meter span {
    position: absolute;
    inset: 0 auto 0 0;
    border-radius: 999px;
  }
  .meter .planned {
    background: repeating-linear-gradient(135deg, #b6dcf2 0 6px, #d9edf8 6px 12px);
  }
  .meter .ready {
    background: linear-gradient(180deg, #8fd0f5, #2b8fd0);
  }
  .kept ul {
    list-style: none;
    margin: 8px 0 0;
    padding: 0;
    display: flex;
    flex-direction: column;
    gap: 4px;
    max-height: 280px;
    overflow-y: auto;
  }
  .kept li {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 4px 8px;
    border-radius: 8px;
    background: rgba(255, 255, 255, 0.6);
    font-size: 13px;
  }
  .kept li .grow {
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .kept small {
    font-size: 11.5px;
    color: #31506a;
    white-space: nowrap;
  }
  .why {
    padding: 1px 8px;
    border-radius: 999px;
    font-size: 11px;
    font-weight: 700;
    white-space: nowrap;
    color: #0b2a45;
    background: #e3f2fb;
    border: 1px solid #b4d8ee;
  }
  .why.pick {
    background: #f3e9fd;
    border-color: #cdb1ee;
  }
  .why.finished,
  .why.earlier {
    opacity: 0.7;
  }

  :global(:root[data-theme="teatime"]) {
    .meter {
      background: var(--tt-dimple);
      box-shadow: inset 0 1px 2px rgba(110, 70, 25, 0.3);
    }
    .meter .planned {
      background: repeating-linear-gradient(135deg, #f6dfa2 0 6px, #fcf0cc 6px 12px);
    }
    .meter .ready {
      background: var(--tt-scarf);
    }
    .kept li {
      background: var(--tt-paper);
    }
    .kept small {
      color: var(--tt-milky);
    }
    .why {
      color: var(--tt-tea);
      background: #fff8e8;
      border-color: #d6b77b;
    }
    .why.pick {
      background: #f8e2da;
      border-color: #d99a86;
    }
    .head p,
    .device small {
      color: var(--tt-milky);
    }
    .err {
      color: var(--tt-jam-deep);
    }
    .num {
      border-radius: 12px;
      border: 2px solid #d6b77b;
      background: #fff8e8;
    }
  }
</style>
