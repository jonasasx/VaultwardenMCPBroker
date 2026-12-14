import type { Dict } from '../../index';

export default {
  // Update method
  'updates.policy.label': '更新方式',
  'updates.policy.auto': '自动安装',
  'updates.policy.notify': '仅通知',
  'updates.policy.off': '不检查',
  'updates.policy.autoHelp': 'Broker 会检查更新，下载已签名的版本，并在没有代理请求等待回复时安装。',
  'updates.policy.notifyHelp': 'Broker 会检查更新并通知您。您可以点击“立即更新”按钮自行安装新版本。必需的更新会自动安装。',
  'updates.policy.offHelp': 'Broker 不会查找更新。您可以点击“立即检查”按钮手动检查。',

  // State line
  'updates.status.unchecked': '尚未检查过。',
  'updates.status.upToDate': '您使用的是最新版本。',
  'updates.status.upToDateChecked': '您使用的是最新版本。检查时间：{date}。',
  'updates.status.available': '有可用的版本 {version}。',
  'updates.status.availableChecked': '有可用的版本 {version}。检查时间：{date}。',
  'updates.status.availableForced': '有可用的版本 {version}。必须更新：您的版本已不再受支持。',
  'updates.status.applying': '正在更新到版本 {version}。Broker 将重启，窗口会断开连接几秒钟。',
  'updates.status.error': '无法检查更新。',
  'updates.status.errorChecked': '无法检查更新。上次尝试：{date}。',

  // Result of the last update
  'updates.result.applied': '{date}：已从版本 {from} 更新到 {to}。',
  'updates.result.rolledBack': '{date}：更新到版本 {to} 失败，已恢复到版本 {from}。',
  'updates.result.failed': '{date}：更新到版本 {to} 失败。',

  // Settings section
  'updates.currentVersion': '已安装的版本',
  'updates.checkNow': '立即检查',
  'updates.updateNow': '立即更新',
  'updates.waitApprovals': '回复完代理的请求后，此按钮才可用。',
  'updates.consent.title': '密码库将被锁定',
  'updates.consent.confirm': '更新并锁定',
  'updates.consent.text': '目前密码只保存在 Broker 的内存中。更新后 Broker 会重启并忘记密码：在您再次输入密码库密码之前，代理无法使用条目。',

  // Banner on the home page
  'updates.banner.released': '版本 {version} 已发布。',
  'updates.banner.forced': '必须更新：您的版本已不再受支持。',
  'updates.banner.install': '您可以在设置中安装。',
  'updates.banner.open': '打开设置',
} satisfies Dict;
