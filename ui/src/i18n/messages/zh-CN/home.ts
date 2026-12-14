import type { Dict } from '../../index';

export default {
  // Home page
  'home.title': '主页',
  'home.pending.title': '等待您的决定',
  'home.pending.emptyTitle': '没有等待回复的请求',
  'home.pending.emptyText': '当代理需要使用密码库中的条目时，请求会显示在这里，窗口也会自动打开。',
  'home.recent.title': '最近活动',
  'home.recent.viewAll': '完整日志',
  'home.recent.emptyTitle': '还没有任何活动',
  'home.recent.emptyText': '代理对条目的请求和您的回复会显示在这里。',

  // Status card: unlocked
  'home.status.until.date': '有效期至 {date}',
  'home.status.until.restart': '有效期至 Broker 重启',
  'home.status.unlockedTitle': '密码库已解锁，{until}',
  'home.status.unlockedNote': '完成：密码库已解锁，{until}。之后 Broker 会再次要求输入密码库密码。',
  'home.status.agentsOnline': { other: '已连接 {count} 个代理' },
  'home.status.noAgents': '目前没有已连接的代理',
  'home.status.lockNow': '立即锁定',
  'home.status.shorten': '缩短时长',
  'home.status.weakened': '保护已减弱',
  'home.status.weakenedSentence': '{parts}。',
  'home.status.weakenedNoAsk': '代理首次使用条目时，Broker 不会询问您',
  'home.status.weakenedAnyHost': '密码可以发送到任何地址，而不仅限于条目中的地址',
  'home.status.weakenedFix': '在设置中开启保护',

  // Status card: locked
  'home.status.restoring': '正在恢复对密码库的访问…',
  'home.status.needPassword': '需要输入密码库密码',
  'home.status.lockedLead': '密码库已锁定：代理无法使用条目，它们的请求会被拒绝。',
  'home.status.restoringDetail': 'Broker 正在与服务器核对已保存的登录，这需要几秒钟。',
  'home.status.agentStopped': '有代理已停止',
  'home.status.agentStoppedItem': '{agent} 无法获取“{item}”的密码：密码库已锁定。',
  'home.status.agentStoppedNoItem': '{agent} 无法获取密码：密码库已锁定。',
  'home.status.agentStoppedHint': '请输入密码库密码，然后让代理再试一次。',

  // Dialog: shorten the retention period
  'home.term.title': '缩短密码的记忆时长',
  'home.term.current': '密码的记忆时长：{until}。在这里只能缩短时长。如需延长，请锁定密码库并重新输入密码，新的时长在那里选择。',
  'home.term.label': '记住密码的时间最长不超过（从您上次输入时算起）',
  'home.term.memoryOnly': '密码只会记住到 Broker 重启为止，没有更短的时长了。',
  'home.term.lockAndRelogin': '锁定并重新输入密码',
  'home.term.cancel': '取消',
  'home.lockConfirm.title': '锁定密码库？',
  'home.lockConfirm.confirm': '锁定',
  'home.lockConfirm.text': '在您再次输入密码库密码之前，代理无法使用条目。您也可以在那里选择新的时长。',

  // Agents list (home, wizard, settings)
  'home.agents.restartHint': '如果代理已在运行，请重启它：先关闭再重新打开，它才能发现 Broker。',
  'home.agents.state.connected': '已连接',
  'home.agents.state.notConnected': '已找到，未连接',
  'home.agents.state.repair': '连接需要修复',
  'home.agents.state.notInstalled': '未找到',
  'home.agents.state.manual': '需要手动操作',
  'home.agents.state.unavailable': '不可用',
  'home.agents.foundRestart': '已找到，请重启代理',
  'home.agents.connect': '连接',
  'home.agents.repair': '修复连接',
  'home.agents.disconnect': '断开连接',
  'home.agents.hubNote': '状态来自这台电脑上 Agent Hub 的连接列表。只能在 Agent Hub 中移除连接。',
  'home.agents.copyConfig': '复制配置',
  'home.agents.copied': '已复制',
  'home.agents.copyFailed': '复制失败。请选中文本后手动复制。',

  // Protection of the agent's browser
  'home.wrap.emptyTitle': '未找到合适的工具',
  'home.wrap.expertIntro': 'Broker 包装的命令：',
} satisfies Dict;
