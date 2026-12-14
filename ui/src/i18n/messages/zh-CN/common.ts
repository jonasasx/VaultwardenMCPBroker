import type { Dict } from '../../index';

export default {
  'common.close': '关闭',
  'common.cancel': '取消',
  'common.retry': '重试',
  'common.loading': '加载中…',
  'common.expertTitle': '高级用户',
  'common.password.show': '显示密码',
  'common.password.hide': '隐藏密码',
  'common.support.copy': '复制详情以便联系支持',
  'common.support.copied': '详情已复制',
  'common.support.copyFailed': '复制失败。请告知管理员：“{code}”。',
  'common.risk.askOnFirstUse.title': '关闭首次使用条目时的询问？',
  'common.risk.askOnFirstUse.text':
    '目前，在您允许之前，代理无法使用条目。关闭询问后，这台电脑上的任何代理都可以在您不知情的情况下使用密码库中的任何条目。只有在您信任此处运行的所有代理时才可关闭。',
  'common.risk.askOnFirstUse.confirm': '仍然关闭',
  'common.risk.bindHost.title': '关闭与条目地址的绑定？',
  'common.risk.bindHost.text':
    '目前，Broker 只会把密码提供给发往条目中所列网站的网络请求。关闭绑定后，代理可以把条目中的密码发送到任何地址，包括不属于您的地址。只有在您明白为何需要时才可关闭。',
  'common.risk.bindHost.confirm': '仍然关闭',
  'common.risk.unattended.title': '开启无人值守模式？',
  'common.risk.unattended.text':
    '代理将不经询问获取密码库中的任何密码、令牌或密钥，请求不再出现。代理，或任何能把文本送到代理面前的人（网页、文件、消息：提示词注入），都可以取走密码库中的全部机密。你只能事后在活动日志中看到。带有地址的条目的地址检查仍然有效。仅在屏幕前没有人回答请求的计算机上开启。',
  'common.risk.unattended.confirm': '开启无人值守模式',
  'common.risk.unattended.keep': '继续询问',
  'common.risk.explain': '为确认是您本人操作，请输入下方显示的验证码。验证码有效期为 2 分钟。',
  'common.risk.stale': '之前的验证码已过期或输入有误。已显示新的验证码。',
  'common.risk.codeLabel': '确认码',
  'common.risk.enterCode': '输入验证码',
  'common.risk.keep': '保持开启',
} satisfies Dict;
