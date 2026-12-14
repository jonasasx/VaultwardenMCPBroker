import type { Dict } from '../../index';

export default {
  'wizard.title': '连接 Broker',
  'wizard.intro': 'Broker 让代理无需看到密码值就能使用您密码库中的密码。设置只需几分钟。',
  'wizard.stepsLabel': '设置步骤',
  'wizard.step.vault': '密码库和密码',
  'wizard.step.agents': '代理',
  'wizard.step.requests': '请求',
  'wizard.stepAnnounce': '第 {step} 步，共 {total} 步：{name}',

  'wizard.vault.title': '登录密码库',
  'wizard.vault.text': '请说明您的密码保存在哪里，并输入密码库密码。Broker 会先检查地址，再发送密码。',
  'wizard.vault.submit': '登录密码库',

  'wizard.agents.title': '连接代理',
  'wizard.agents.text': 'Broker 在这台电脑上找到的代理。已连接的代理可以通过 Broker 使用密码库中的条目。',
  'wizard.agents.unlockedDefault': '密码库已解锁。',
  'wizard.agents.noValues': '密码绝不会显示给代理：Broker 会自行填入。',
  'wizard.next': '继续',

  'wizard.check.title': '检查一切是否正常',
  'wizard.check.restart': '重启代理：先关闭再重新打开。重启之前，它不知道 Broker 的存在。',
  'wizard.check.ask': '让代理用密码库中的密码做点什么，例如：“打开这个网站，并用我密码库中的条目登录。”',
  'wizard.check.approve': '请求会显示在这里的主页上。请确认代理具体要做什么，然后点击“仅允许一次”。',
  'wizard.requests.title': '如何处理请求？',
  'wizard.requests.text': '当代理想使用密码库中的密码时，Broker 可以每次都询问你，也可以不经询问全部放行。',
  'wizard.requests.defaultNotice': '已预选无人值守模式。如果想自己回答请求，请选择“每个请求都询问我”。',
  'wizard.requests.group': '请求的处理方式',
  'wizard.requests.ask': '每个请求都询问我',
  'wizard.requests.askHint': '你会看到代理究竟想做什么，然后回答：仅允许一次、始终允许（针对某个网站）或拒绝。以后可以在设置中更改。',
  'wizard.requests.never': '从不询问我',
  'wizard.requests.neverHint': '无人值守模式：代理无需询问你即可获取机密。适用于代理运行时屏幕前没有人的计算机。你可以随时重新开启询问。',
  'wizard.done': '前往主页',
} satisfies Dict;
