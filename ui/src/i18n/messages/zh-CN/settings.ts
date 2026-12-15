import type { Dict } from '../../index';

export default {
  'settings.title': '设置',
  'settings.byAgentNotice': '此窗口由代理进程打开，因此无法在这里更改保护设置。请关闭窗口，然后从“开始”菜单打开“Vaultwarden MCP Broker”。',

  'settings.vault.title': '密码库',
  'settings.vault.description': 'Broker 从哪里为代理获取密码和令牌。',
  'settings.vault.serverLabel': '密码库地址',
  'settings.vault.serverHint': '例如：https://vault.example.com',
  'settings.vault.serverHelpLabel': '在哪里可以找到密码库地址？',
  'settings.vault.serverHelp': '管理员会提供该地址，或者它写在密码库的邀请邮件里。如果您没有，请询问管理员。',
  'settings.vault.emailLabel': '账户邮箱',
  'settings.vault.lockFirst':
    '要更改地址或邮箱，请先锁定密码库。Broker 会忘记密码，因此在您再次输入之前，代理无法使用条目。',
  'settings.vault.lockNow': '立即锁定',
  'settings.vault.save': '保存',
  'settings.vault.saved': '密码库已保存。要使用它，请在主页上解锁。',
  'settings.vault.locked': '密码库已锁定。要继续，请在主页上输入您的密码库密码。',
  'settings.vault.changeTitle': '您的密码将发送到另一个地址',
  'settings.vault.changeConfirm': '更改地址',
  'settings.vault.changeBody':
    '您正在更改密码库地址：您的密码库密码将发送到“{newServer}”，而不是“{oldServer}”。只有当管理员给了您这个地址时才可继续。',

  'settings.protection.title': '密码和保护',
  'settings.protection.description': 'Broker 多久不再询问您的密码，以及代理何时需要您的许可。',
  'settings.protection.retentionLabel': '默认密码记忆时长',
  'settings.protection.askLabel': '首次使用条目时询问',
  'settings.protection.askHint':
    '代理首次使用某个条目之前，Broker 会先询问您。如果网站地址与条目中的地址一致，则不会询问：密码只会发送到该地址。',
  'settings.protection.bindLabel': '绑定到条目的地址',
  'settings.protection.bindHint': '密码只会通过网络发送到条目中指定的网站。',
  'settings.protection.idleLabel': '空闲时锁定',
  'settings.protection.idleHint': '如果代理在所选时间内没有使用任何条目，密码库会自动锁定。',
  'settings.protection.policyInvalid': '管理员限制文件已损坏。目前只能选择“直到我重启电脑”。',
  'settings.unattended.title': '无人值守模式',
  'settings.unattended.description': '适用于代理运行时屏幕前没有人的计算机：代理无需询问你即可获取密码和令牌。',
  'settings.unattended.stateOff': '询问已开启：每个请求都由你回答。',
  'settings.unattended.stateOn': '无人值守模式已开启：代理无需询问你即可获取机密。',
  'settings.unattended.endsAt': '将于 {time} 结束，之后询问会自动恢复。',
  'settings.unattended.endsNever': '一直开启，直到你关闭。',
  'settings.unattended.risk':
    '任何代理，以及代理读取的任何内容（网页、文件、消息：提示词注入），都可以取走密码库中的全部机密。你只能事后在活动日志中看到。仍然有效的是：密码库必须已解锁，条目必须存在，有地址的条目只会发送到这些地址，密码仍会从代理看到的输出中隐藏。',
  'settings.unattended.durationLabel': '时长',
  'settings.unattended.duration.1h': '1 小时',
  'settings.unattended.duration.24h': '24 小时',
  'settings.unattended.duration.7d': '7 天',
  'settings.unattended.duration.forever': '直到我关闭',
  'settings.unattended.turnOn': '开启无人值守模式…',
  'settings.unattended.turnOff': '重新开启询问',
  'settings.unattended.turnedOff': '询问已重新开启。',
  'settings.unattended.turnedOn': '无人值守模式已开启。',

  'settings.signal.title': '新请求提醒',
  'settings.signal.description':
    '如果窗口已关闭，Broker 会自行显示 Windows 通知“有代理正在等待您的回复”。这里设置窗口标签页打开期间的提醒方式。',
  'settings.signal.soundLabel': '新请求时播放声音',
  'settings.signal.soundHint': '两声短促的提示音。',
  'settings.signal.notifyLabel': '浏览器通知',
  'settings.signal.notifyHintDenied': '浏览器已阻止此页面的通知。请在网站设置中允许通知。',
  'settings.signal.notifyHint': '标签页不在前台时显示。浏览器会请求您的许可。',
  'settings.signal.unsupported': '此浏览器无法显示通知。',
  'settings.signal.denied': '浏览器未允许通知。请在地址栏的网站设置中为此页面允许通知，然后再次开启此选项。',

  'settings.agents.title': '代理',
  'settings.agents.description': '这台电脑上的哪些代理已连接到 Broker。',
  'settings.wrap.title': '保护代理浏览器中的密码输入',
  'settings.wrap.description':
    '如果代理控制浏览器，Broker 可以自行把密码填入页面，而不让代理看到。代理在重启后才会应用此更改。',
  'settings.updates.title': '更新',
  'settings.updates.description': 'Broker 的新版本由开发者签名，Broker 不会安装未签名的文件。默认情况下它只会告诉您有新版本发布，由您自己安装。',
  'settings.updates.policySaved': '更新方式已保存。',

  'settings.about.title': '关于',
  'settings.about.version': '版本',
  'settings.about.connected': '已连接的代理',
  'settings.about.found': '在这台电脑上找到',
  'settings.about.foundNone': '未找到',
  'settings.about.limit': '管理员限制',
  'settings.about.limitDays': {
    other: '密码最多只能记住 {count} 天',
  },
  'settings.about.limitSession': '密码只会记住到 Broker 重启为止',
  'settings.expert.address': '窗口地址：{address}。该窗口只能从这台电脑访问，其会话保存在标签页的内存中。',
  'settings.expert.commands':
    '从命令行打开窗口：{open}。状态：{status}。锁定：{lock}。',
  'settings.expert.keyStore':
    'Broker 保存的不是密码，而是存放在系统受保护密钥存储中的加密访问密钥。其有效期在上方设置。',

  'settings.language.title': '语言',
  'settings.language.description': '此窗口的语言。所选语言保存在 Broker 中，因此其他窗口也会使用。',
  'settings.language.group': '界面语言',
  'settings.language.system': '跟随系统',
  'settings.language.systemNow': '当前为{language}',
  'settings.verifyUnavailable':
    '系统确认已开启，但这台电脑无法在其屏幕上询问您，因此这里会拒绝降低保护级别的更改，以及放行代理的答复。',
  'settings.verification.title':
    '操作系统确认',
  'settings.verification.description':
    '可选的严格模式。开启后，在已保存的登录离开 Broker 之前、降低保护级别之前以及放行代理之前，操作系统会在这台电脑的屏幕上询问您。',
  'settings.verification.label':
    '在屏幕上询问我',
  'settings.verification.hint':
    '默认关闭：Broker 信任已登录这台电脑的人。系统会通过 PIN、指纹或账户密码询问。',
  'settings.verification.limits':
    '这是可选的额外加固。这台电脑上同一用户的进程本来就能读取已保存的登录，而且在此模式关闭期间，以您的身份运行的代理也可以更改这些设置。在受管理的电脑上，使用独立用户或容器更安全。',
  'settings.verification.pinned':
    '管理员要求进行此确认，因此无法在这里关闭。',
  'settings.verification.turnedOn':
    '系统确认已开启。',
  'settings.verification.turnedOff':
    '系统确认已关闭。',
} satisfies Dict;
