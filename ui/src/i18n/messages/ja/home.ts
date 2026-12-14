import type { Dict } from '../../index';

export default {
  // Home page
  'home.title': 'ホーム',
  'home.pending.title': '判断待ち',
  'home.pending.emptyTitle': '回答待ちはありません',
  'home.pending.emptyText': 'エージェントが保管庫のアイテムを必要とすると、リクエストがここに表示され、ウィンドウが自動的に開きます。',
  'home.recent.title': '最近のアクティビティ',
  'home.recent.viewAll': 'ログをすべて表示',
  'home.recent.emptyTitle': 'まだ何も起きていません',
  'home.recent.emptyText': 'エージェントからのアイテムのリクエストと、あなたの回答がここに表示されます。',

  // Status card: unlocked
  'home.status.until.date': '{date}まで',
  'home.status.until.restart': 'ブローカーが再起動するまで',
  'home.status.unlockedTitle': '保管庫のロックを解除済み（{until}）',
  'home.status.unlockedNote': '完了しました。保管庫は{until}ロック解除されています。その後、ブローカーは再び保管庫のパスワードを求めます。',
  'home.status.agentsOnline': { other: '{count}個のエージェントが接続中' },
  'home.status.noAgents': '現在接続中のエージェントはありません',
  'home.status.lockNow': '今すぐロック',
  'home.status.shorten': '期間を短縮',
  'home.status.weakened': '保護が弱められています',
  'home.status.weakenedSentence': '{parts}。',
  'home.status.weakenedNoAsk': 'エージェントが初めてアイテムを使うとき、ブローカーは確認しません',
  'home.status.weakenedAnyHost': 'パスワードをアイテムのアドレス以外のどのアドレスにも送信できます',
  'home.status.weakenedFix': '設定で保護をオンにする',

  // Status card: locked
  'home.status.restoring': '保管庫へのアクセスを復元しています…',
  'home.status.needPassword': '保管庫のパスワードが必要です',
  'home.status.lockedLead': '保管庫はロックされています。エージェントはアイテムを使えず、リクエストは拒否されます。',
  'home.status.restoringDetail': 'ブローカーは保存済みのサインインをサーバーで確認しています。数秒かかります。',
  'home.status.agentStopped': 'エージェントが停止しました',
  'home.status.agentStoppedItem': '{agent}は「{item}」のパスワードを取得できませんでした。保管庫がロックされています。',
  'home.status.agentStoppedNoItem': '{agent}はパスワードを取得できませんでした。保管庫がロックされています。',
  'home.status.agentStoppedHint': '保管庫のパスワードを入力してから、エージェントにもう一度試すよう伝えてください。',

  // Dialog: shorten the retention period
  'home.term.title': 'パスワードを記憶する期間を短縮',
  'home.term.current': 'パスワードは{until}記憶されます。ここでは期間を短くすることしかできません。延長するには、保管庫をロックしてからパスワードを入力し直してください。新しい期間はそこで選択します。',
  'home.term.label': 'パスワードを記憶する期間の上限（最後に入力した時点から計算）',
  'home.term.memoryOnly': 'パスワードはブローカーが再起動するまでのみ記憶されます。これより短い期間はありません。',
  'home.term.lockAndRelogin': 'ロックしてパスワードを入力し直す',
  'home.term.cancel': 'キャンセル',
  'home.lockConfirm.title': '保管庫をロックしますか？',
  'home.lockConfirm.confirm': 'ロック',
  'home.lockConfirm.text': '保管庫のパスワードを再び入力するまで、エージェントはアイテムを使えません。新しい期間もそこで選べます。',

  // Agents list (home, wizard, settings)
  'home.agents.restartHint': 'すでに起動しているエージェントは、一度閉じてから開き直してください。それでブローカーが認識されます。',
  'home.agents.state.connected': '接続済み',
  'home.agents.state.notConnected': '検出済み・未接続',
  'home.agents.state.repair': '接続の修復が必要',
  'home.agents.state.notInstalled': '見つかりません',
  'home.agents.state.manual': '手動の操作が必要',
  'home.agents.state.unavailable': '利用不可',
  'home.agents.foundRestart': '検出済み。エージェントを再起動してください',
  'home.agents.connect': '接続',
  'home.agents.repair': '接続を修復',
  'home.agents.disconnect': '切断',
  'home.agents.hubNote': '状態はこのコンピューター上の Agent Hub の接続リストから取得しています。接続の削除は Agent Hub 側でのみ行えます。',
  'home.agents.copyConfig': '設定をコピー',
  'home.agents.copied': 'コピーしました',
  'home.agents.copyFailed': 'コピーできませんでした。テキストを選択して手動でコピーしてください。',

  // Protection of the agent's browser
  'home.wrap.emptyTitle': '対応するツールが見つかりません',
  'home.wrap.expertIntro': 'ブローカーがラップするコマンド：',
} satisfies Dict;
