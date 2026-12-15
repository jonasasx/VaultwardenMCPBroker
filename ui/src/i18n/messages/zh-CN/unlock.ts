import type { Dict } from '../../index';

export default {
  'unlock.submit': '解锁',
  'unlock.checking': '正在检查地址…',
  'unlock.wait': '请等待 {seconds} 秒',

  // Validation and flow messages
  'unlock.validate.passwordEmpty': '请输入密码库密码',
  'unlock.validate.codeEmpty': '请输入验证码',
  'unlock.validate.codeDigits': '验证码只能包含数字',
  'unlock.codeLimit': '验证码已连续输错三次。请重新输入密码库密码，Broker 会请求新的验证码。',

  // Second step: verification code
  'unlock.twofactor.title': '验证码',
  'unlock.twofactor.why': '密码库要求您再次确认是本人操作。这是为了保护您的账户，而不是 Broker。您无需再次输入密码。',
  'unlock.twofactor.authenticatorHelp': '请打开手机上的身份验证器应用，输入此密码库的六位验证码。',
  'unlock.twofactor.emailHelp': '密码库会向您的邮箱发送验证码。请点击“通过邮件发送验证码”，然后在下方输入。',
  'unlock.twofactor.methodLabel': '验证方式',
  'unlock.twofactor.methodApp': '身份验证器应用',
  'unlock.twofactor.methodEmail': '邮件验证码',
  'unlock.twofactor.sendEmail': '通过邮件发送验证码',
  'unlock.twofactor.resendEmail': '重新发送验证码',
  'unlock.twofactor.emailSent': '验证码已发送，请查收邮件。',
  'unlock.twofactor.attempt': '第 {attempt} 次尝试，共 {max} 次。',
  'unlock.twofactor.codeLabel': '验证码',
  'unlock.twofactor.codePlaceholder': '123456',
  'unlock.twofactor.back': '返回输入密码',
  'unlock.twofactor.confirm': '确认',

  // Errors with a next step
  'unlock.unsupported.hint': '解决办法：在浏览器中登录密码库，打开账户设置，启用身份验证器应用验证码或邮件验证码，然后回到这里。',
  'unlock.newDevice.hint': '解决办法：打开密码库发来的邮件，确认新设备，然后再次点击“{submit}”。',

  // Connect mode (setup wizard)
  'unlock.server.label': '密码库地址',
  'unlock.server.hintSuggested': '该地址由您的管理员提供。如果您拿到的是另一个地址，请替换。',
  'unlock.server.hintExample': '例如：https://vault.example.com',
  'unlock.server.placeholder': 'https://vault.example.com',
  'unlock.server.helpLabel': '在哪里可以找到？',
  'unlock.server.help': '管理员会提供密码库的地址，或者它写在邀请邮件里。地址通常形如 https://vault.example.com。如果您没有地址，请询问管理员。',
  'unlock.server.invalid': '地址无效',
  'unlock.server.checkFailed': '无法检查地址',
  'unlock.server.continueAnyway': '仍然继续',
  'unlock.email.label': '账户邮箱',
  'unlock.email.hint': '即您登录密码库时使用的邮箱。',
  'unlock.email.placeholder': 'name@example.com',

  // Password step
  'unlock.password.label': '密码库密码',
  'unlock.password.forgotLabel': '忘记密码了？',
  'unlock.password.forgot': 'Broker 不知道该密码，也无法找回。请联系密码库管理员，他们可以帮您重置访问权限。',
  'unlock.password.safeLabel': '为什么在这里输入密码是安全的？',
  'unlock.password.safe': '此页面由 Broker 在您的电脑上自行打开，无法从网络访问。密码只会发送到您的密码库服务器，不会被保存在任何地方：既不在窗口中，也不在日志里。',

  // Confirmation of a changed server
  'unlock.confirmServer.title': '密码将发送到另一个地址',
  'unlock.confirmServer.confirm': '将密码发送到新地址',
  'unlock.confirmServer.cancel': '取消',
  'unlock.confirmServer.text': '您正在更改密码库地址：密码库密码将发送到“{url}”，而不是“{saved}”。只有当管理员给了您这个地址时才可继续。',
} satisfies Dict;
