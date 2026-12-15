import type { Dict } from '../../index';

export default {
  'permissions.title': '許可',
  'permissions.intro':
    '「常に許可」で答えた内容の一覧です。Webサイトの場合、許可は1つのエージェント、1つのアイテム、1つのアドレスに対して有効です。取り消すと、ブローカーは再び確認します。',
  'permissions.revoked': '許可を取り消しました：{agent}、アイテム「{item}」。次回からブローカーが再び確認します。',
  'permissions.revokedAll': 'すべての許可を取り消しました。次回からブローカーはすべてのアイテムについて再び確認します。',
  'permissions.notInLog': 'ログに見つかりません',
  'permissions.revokeAll': 'すべて取り消す',
  'permissions.empty.title': '「常に」許可したものはまだありません',
  'permissions.empty.hint': 'エージェントがアイテムの利用を求めたときに「常に許可」を選ぶと、その許可がここに表示されます。',
  'permissions.table.aria': '「常に許可」の許可',
  'permissions.table.agent': 'エージェント',
  'permissions.table.item': 'アイテム',
  'permissions.table.scope': 'アドレスまたは操作',
  'permissions.table.given': '許可日',
  'permissions.table.lastUsed': '最終使用',
  'permissions.table.actions': '操作',
  'permissions.card.given': '許可日：{date}',
  'permissions.card.lastUsed': '最終使用：{date}',
  'permissions.revoke': '取り消す',
  'permissions.revoking': '取り消し中…',
  'permissions.revokeAria': '取り消す：{agent}、{item}',
  'permissions.dialog.title': 'すべての許可を取り消しますか？',
  'permissions.dialog.body': 'ブローカーは「常に許可」の回答（{count}件）をすべて忘れます。エージェントは、すべてのアイテムについて再びあなたに確認する必要があります。',
} satisfies Dict;
