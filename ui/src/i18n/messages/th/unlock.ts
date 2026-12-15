import type { Dict } from '../../index';

export default {
  'unlock.submit': 'ปลดล็อก',
  'unlock.checking': 'กำลังตรวจสอบที่อยู่…',
  'unlock.wait': 'รอ {seconds} วิ',

  // Validation and flow messages
  'unlock.validate.passwordEmpty': 'ป้อนรหัสผ่านของคลัง',
  'unlock.validate.codeEmpty': 'ป้อนรหัสยืนยัน',
  'unlock.validate.codeDigits': 'รหัสต้องเป็นตัวเลขเท่านั้น',
  'unlock.codeLimit': 'ป้อนรหัสผิดสามครั้ง ให้ป้อนรหัสผ่านของคลังอีกครั้ง แล้วโบรกเกอร์จะขอรหัสใหม่',

  // Second step: verification code
  'unlock.twofactor.title': 'รหัสยืนยัน',
  'unlock.twofactor.why': 'คลังรหัสผ่านขอให้คุณยืนยันตัวตนอีกครั้ง เพื่อปกป้องบัญชีของคุณ ไม่ใช่เพื่อโบรกเกอร์ คุณไม่ต้องป้อนรหัสผ่านอีก',
  'unlock.twofactor.authenticatorHelp': 'เปิดแอปยืนยันตัวตนบนโทรศัพท์ แล้วป้อนรหัสหกหลักของคลังรหัสผ่านนี้',
  'unlock.twofactor.emailHelp': 'คลังรหัสผ่านจะส่งรหัสไปที่อีเมลของคุณ กด “ส่งรหัสทางอีเมล” แล้วป้อนรหัสด้านล่าง',
  'unlock.twofactor.methodLabel': 'วิธียืนยัน',
  'unlock.twofactor.methodApp': 'แอปยืนยันตัวตน',
  'unlock.twofactor.methodEmail': 'รหัสทางอีเมล',
  'unlock.twofactor.sendEmail': 'ส่งรหัสทางอีเมล',
  'unlock.twofactor.resendEmail': 'ส่งรหัสอีกครั้ง',
  'unlock.twofactor.emailSent': 'ส่งรหัสแล้ว ตรวจสอบอีเมลของคุณ',
  'unlock.twofactor.attempt': 'ครั้งที่ {attempt} จาก {max}',
  'unlock.twofactor.codeLabel': 'รหัส',
  'unlock.twofactor.codePlaceholder': '123456',
  'unlock.twofactor.back': 'กลับไปที่รหัสผ่าน',
  'unlock.twofactor.confirm': 'ยืนยัน',

  // Errors with a next step
  'unlock.unsupported.hint': 'สิ่งที่ต้องทำ: ลงชื่อเข้าใช้คลังรหัสผ่านในเบราว์เซอร์ เปิดการตั้งค่าบัญชี เปิดใช้รหัสจากแอปยืนยันตัวตนหรือรหัสทางอีเมล แล้วกลับมาที่นี่',
  'unlock.newDevice.hint': 'สิ่งที่ต้องทำ: เปิดอีเมลจากคลังรหัสผ่าน ยืนยันอุปกรณ์ใหม่ แล้วกด “{submit}” อีกครั้ง',

  // Connect mode (setup wizard)
  'unlock.server.label': 'ที่อยู่ของคลังรหัสผ่าน',
  'unlock.server.hintSuggested': 'ผู้ดูแลระบบของคุณแนะนำที่อยู่นี้ หากคุณได้รับที่อยู่อื่น ให้แทนที่',
  'unlock.server.hintExample': 'ตัวอย่างเช่น https://vault.example.com',
  'unlock.server.placeholder': 'https://vault.example.com',
  'unlock.server.helpLabel': 'ดูได้ที่ไหน',
  'unlock.server.help': 'ผู้ดูแลระบบของคุณให้ที่อยู่ของคลังรหัสผ่านไว้ หรืออยู่ในคำเชิญ มักมีหน้าตาแบบ https://vault.example.com หากไม่มีที่อยู่ ให้ถามผู้ดูแลระบบ',
  'unlock.server.invalid': 'ที่อยู่ไม่ถูกต้อง',
  'unlock.server.checkFailed': 'ตรวจสอบที่อยู่ไม่ได้',
  'unlock.server.continueAnyway': 'ดำเนินการต่อ',
  'unlock.email.label': 'อีเมลของบัญชี',
  'unlock.email.hint': 'อีเมลที่คุณใช้ลงชื่อเข้าใช้คลังรหัสผ่าน',
  'unlock.email.placeholder': 'name@example.com',

  // Password step
  'unlock.password.label': 'รหัสผ่านของคลัง',
  'unlock.password.forgotLabel': 'ลืมรหัสผ่านใช่ไหม',
  'unlock.password.forgot': 'โบรกเกอร์ไม่รู้รหัสผ่านและกู้คืนให้ไม่ได้ ให้ถามผู้ดูแลคลังรหัสผ่าน เขาช่วยรีเซ็ตการเข้าถึงได้',
  'unlock.password.safeLabel': 'ทำไมการป้อนรหัสผ่านที่นี่จึงปลอดภัย',
  'unlock.password.safe': 'หน้านี้เปิดโดยโบรกเกอร์เองบนคอมพิวเตอร์ของคุณ และเข้าถึงจากเครือข่ายไม่ได้ รหัสผ่านถูกส่งไปยังเซิร์ฟเวอร์คลังรหัสผ่านของคุณเท่านั้น และไม่ถูกเก็บไว้ที่ใดเลย ทั้งในหน้าต่างและในบันทึก',

  // Confirmation of a changed server
  'unlock.confirmServer.title': 'รหัสผ่านจะถูกส่งไปยังที่อยู่อื่น',
  'unlock.confirmServer.confirm': 'ส่งรหัสผ่านไปยังที่อยู่ใหม่',
  'unlock.confirmServer.cancel': 'ยกเลิก',
  'unlock.confirmServer.text': 'คุณกำลังเปลี่ยนที่อยู่ของคลังรหัสผ่าน รหัสผ่านของคลังจะถูกส่งไปที่ “{url}” แทน “{saved}” ดำเนินการต่อเฉพาะเมื่อผู้ดูแลระบบให้ที่อยู่นี้แก่คุณ',
} satisfies Dict;
