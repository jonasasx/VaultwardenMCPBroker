import type { Dict } from '../../index';

export default {
  // Update method
  'updates.policy.label': 'アップデートの方法',
  'updates.policy.auto': '自動でインストール',
  'updates.policy.notify': '通知のみ',
  'updates.policy.off': '確認しない',
  'updates.policy.autoHelp':
    'ブローカーはアップデートを確認し、署名付きのバージョンをダウンロードして、エージェントのリクエストが待機していないときに自動でインストールします。その後、新しいコードがあなたの確認なしに実行されます。リリースチャネルを信頼できる場合にのみオンにしてください。',
  'updates.policy.notifyHelp': '既定の設定です。ブローカーはアップデートを確認して知らせ、ワンクリックでインストールできます。必須のアップデートも表示されるだけで、あなたの操作なしにはインストールされません。',
  'updates.policy.offHelp': 'ブローカーはアップデートを探しません。「今すぐ確認」ボタンで手動で確認できます。',

  // State line
  'updates.status.unchecked': 'まだ確認していません。',
  'updates.status.upToDate': '最新バージョンです。',
  'updates.status.upToDateChecked': '最新バージョンです。確認日時：{date}。',
  'updates.status.available': 'バージョン{version}が利用できます。',
  'updates.status.availableChecked': 'バージョン{version}が利用できます。確認日時：{date}。',
  'updates.status.availableForced': 'バージョン{version}が利用できます。必須です。お使いのバージョンはサポートが終了しています。',
  'updates.status.applying': 'バージョン{version}にアップデートしています。ブローカーが再起動し、ウィンドウの接続が数秒間切れます。',
  'updates.status.error': 'アップデートを確認できませんでした。',
  'updates.status.errorChecked': 'アップデートを確認できませんでした。最後の試行：{date}。',
  'updates.checking': 'アップデートを確認しています…',
  'updates.downloading': 'バージョン {version} をダウンロードし、署名を検証しています…',

  // Result of the last update
  'updates.result.applied': '{date}：バージョン{from}からバージョン{to}にアップデートしました。',
  'updates.result.rolledBack': '{date}：バージョン{to}へのアップデートに失敗したため、バージョン{from}に戻しました。',
  'updates.result.failed': '{date}：バージョン{to}へのアップデートに失敗しました。',

  // Settings section
  'updates.currentVersion': 'インストール済みのバージョン',
  'updates.checkNow': '今すぐ確認',
  'updates.updateNow': '今すぐアップデート',
  'updates.waitApprovals': 'エージェントのリクエストに回答すると、ボタンが使えるようになります。',
  'updates.consent.title': '保管庫がロックされます',
  'updates.consent.confirm': 'アップデートしてロック',
  'updates.consent.text': '現在、パスワードはブローカーのメモリ内にのみ保持されています。アップデート後にブローカーが再起動してパスワードを忘れるため、保管庫のパスワードを再び入力するまで、エージェントはアイテムを使えません。',

  // Banner on the home page
  'updates.banner.released': 'バージョン{version}が公開されました。',
  'updates.banner.forced': '必須です。お使いのバージョンはサポートが終了しています。',
  'updates.banner.install': 'ブローカーが自動でインストールすることはありません。',
  'updates.banner.open': '設定を開く',
  'updates.banner.installNow': 'アップデートをインストール',
  'updates.banner.installing': 'インストール中…',
} satisfies Dict;
