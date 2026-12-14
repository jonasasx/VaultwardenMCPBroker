import type { Dict } from '../../index';

export default {
  'common.close': '閉じる',
  'common.cancel': 'キャンセル',
  'common.retry': '再試行',
  'common.loading': '読み込み中…',
  'common.expertTitle': '上級者向け',
  'common.password.show': 'パスワードを表示',
  'common.password.hide': 'パスワードを非表示',
  'common.support.copy': 'サポート用の詳細をコピー',
  'common.support.copied': '詳細をコピーしました',
  'common.support.copyFailed': 'コピーできませんでした。管理者に「{code}」をお伝えください。',
  'common.risk.askOnFirstUse.title': 'アイテムを初めて使うときの確認をオフにしますか？',
  'common.risk.askOnFirstUse.text':
    '現在は、許可しない限りエージェントはアイテムを使えません。確認をオフにすると、このコンピューター上のどのエージェントも、あなたに知られることなく保管庫のあらゆるアイテムを使えるようになります。ここで動作しているすべてのエージェントを信頼できる場合にのみ、オフにしてください。',
  'common.risk.askOnFirstUse.confirm': 'それでもオフにする',
  'common.risk.bindHost.title': 'アイテムのアドレスへの紐付けをオフにしますか？',
  'common.risk.bindHost.text':
    '現在、ブローカーはアイテムに登録されているサイトへのネットワークリクエストにのみパスワードを渡します。紐付けをオフにすると、エージェントはアイテムのパスワードを、第三者のものを含むどのアドレスにも送信できるようになります。必要な理由を理解している場合にのみ、オフにしてください。',
  'common.risk.bindHost.confirm': 'それでもオフにする',
  'common.risk.unattended.title': '無人モードをオンにしますか？',
  'common.risk.unattended.text':
    'エージェントは、確認なしで保管庫内のあらゆるパスワード、トークン、鍵を取得できるようになり、リクエストは表示されなくなります。エージェント、またはエージェントにテキストを読ませることができる第三者（Webページ、ファイル、メッセージ経由のプロンプトインジェクション）は、保管庫にあるすべてのシークレットを引き出せます。後からアクティビティログで確認できるだけです。アドレスを持つアイテムのアドレス確認は引き続き有効です。リクエストに答える人が画面の前にいないコンピューターでのみオンにしてください。',
  'common.risk.unattended.confirm': '無人モードをオンにする',
  'common.risk.unattended.keep': '確認を続ける',
  'common.risk.explain': 'ご本人であることを確認するため、下に表示されているコードを入力してください。コードの有効期間は2分です。',
  'common.risk.stale': '前のコードは期限切れか、入力が誤っていました。新しいコードを表示しています。',
  'common.risk.codeLabel': '確認コード',
  'common.risk.enterCode': 'コードを入力',
  'common.risk.keep': 'オンのままにする',
} satisfies Dict;
