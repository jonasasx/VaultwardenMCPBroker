import type { Dict } from '../../index';

export default {
  'permissions.title': '权限',
  'permissions.intro':
    '这里是您用“始终允许”给出的回复。对于网站，一项权限只适用于一个代理、一个条目和一个地址。撤销后，Broker 会再次询问。',
  'permissions.revoked': '权限已撤销：{agent}，条目“{item}”。下次 Broker 会再次询问。',
  'permissions.revokedAll': '所有权限已撤销。下次 Broker 会再次就每个条目询问。',
  'permissions.notInLog': '在日志中未找到',
  'permissions.revokeAll': '全部撤销',
  'permissions.empty.title': '您还没有“始终允许”任何内容',
  'permissions.empty.hint': '当代理请求使用某个条目而您选择“始终允许”时，权限会出现在这里。',
  'permissions.table.aria': '“始终允许”权限',
  'permissions.table.agent': '代理',
  'permissions.table.item': '条目',
  'permissions.table.scope': '地址或操作',
  'permissions.table.given': '授予时间',
  'permissions.table.lastUsed': '上次使用',
  'permissions.table.actions': '操作',
  'permissions.card.given': '授予时间：{date}',
  'permissions.card.lastUsed': '上次使用：{date}',
  'permissions.revoke': '撤销',
  'permissions.revoking': '正在撤销…',
  'permissions.revokeAria': '撤销：{agent}，{item}',
  'permissions.dialog.title': '撤销所有权限？',
  'permissions.dialog.body': 'Broker 将忘记所有“始终允许”的回复（{count} 项）。代理需要再次就每个条目询问您。',
} satisfies Dict;
