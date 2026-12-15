import type { Dict } from '../../index';

export default {
  'errors.noConnection': '无法连接到这台电脑上的 Broker，它可能已停止运行。请关闭窗口，然后从“开始”菜单打开“Vaultwarden MCP Broker”。',
  'errors.timeout': 'Broker 未能及时响应。请重试。',
  'errors.unauthorized': '请关闭窗口，然后从“开始”菜单打开“Vaultwarden MCP Broker”。',
  'errors.badToken':
    '登录链接已失效：它只在半分钟内有效，且只能使用一次。请关闭窗口，然后从“开始”菜单打开“Vaultwarden MCP Broker”。',
  'errors.generic': '操作未成功。请重试；如果错误仍然存在，请复制下方的详情以便联系支持。',
  'errors.form.serverRequired': '请输入密码库地址',
  'errors.form.serverInvalid': '服务器地址无效',
  'errors.form.serverHttps': '服务器地址必须以 https:// 开头',
  'errors.form.emailRequired': '请输入您的电子邮箱',
  'errors.form.emailInvalid': '电子邮箱地址无效',
} satisfies Dict;
