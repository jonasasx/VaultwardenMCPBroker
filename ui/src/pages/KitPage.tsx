import { useState } from 'react';
import PageContainer from '@/components/PageContainer';
import { EmptyState, ErrorState, LoadingState, Notice } from '@/components/StateViews';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from '@/components/ui/card';
import { Dialog, DialogBody, DialogHeader, DialogPopup, DialogTitle, DialogTrigger } from '@/components/ui/dialog';
import { Input } from '@/components/ui/input';
import { Label } from '@/components/ui/label';
import { Select, SelectItem, SelectPopup, SelectTrigger, SelectValue } from '@/components/ui/select';
import { Table, TableBody, TableCell, TableHead, TableHeader, TableRow } from '@/components/ui/table';
import { Switch } from '@/components/ui/switch';
import { Textarea } from '@/components/ui/textarea';

const PRIORITIES = [
  { value: 'high', label: 'Высокий' },
  { value: 'normal', label: 'Обычный' },
  { value: 'low', label: 'Низкий' },
];

/**
 * Витрина UI-kit: все примитивы в обеих темах на одном экране. Здесь смотрят новый примитив и
 * правку контракта; E2E проверяет на ней, что поле, выбор и кнопка одной высоты и одного шрифта.
 */
export default function KitPage() {
  const [priority, setPriority] = useState('normal');
  const [notify, setNotify] = useState(true);

  return (
    <PageContainer title="UI-kit">
      <div className="grid gap-4 lg:grid-cols-2">
        <Card>
          <CardHeader>
            <CardTitle>Кнопки и метки</CardTitle>
            <CardDescription>Варианты кнопок и бейджей</CardDescription>
          </CardHeader>
          <CardContent className="flex flex-col gap-3">
            <div className="flex flex-wrap gap-2">
              <Button>Основная</Button>
              <Button variant="secondary">Вторичная</Button>
              <Button variant="outline">Контурная</Button>
              <Button variant="ghost">Прозрачная</Button>
              <Button variant="destructive">Удалить</Button>
              <Button disabled>Недоступна</Button>
            </div>
            <div className="flex flex-wrap gap-2">
              <Badge>По умолчанию</Badge>
              <Badge variant="secondary">Вторичный</Badge>
              <Badge variant="success">Готово</Badge>
              <Badge variant="warning">Ожидает</Badge>
              <Badge variant="destructive">Ошибка</Badge>
              <Badge variant="info">Справка</Badge>
              <Badge variant="outline">Контур</Badge>
            </div>
          </CardContent>
        </Card>

        <Card>
          <CardHeader>
            <CardTitle>Форма</CardTitle>
            <CardDescription>Поле, выбор и кнопка собраны из одного контракта контрола</CardDescription>
          </CardHeader>
          <CardContent className="flex flex-col gap-3">
            <div className="flex flex-col gap-1.5">
              <Label htmlFor="kit-title">Название</Label>
              <Input id="kit-title" placeholder="Например, отчёт за месяц" />
            </div>
            <div className="flex flex-col gap-1.5">
              <Label htmlFor="kit-notes">Комментарий</Label>
              <Textarea id="kit-notes" placeholder="Необязательно" />
            </div>
            <div data-testid="kit-controls" className="flex flex-wrap items-end gap-2">
              <Input aria-label="Поиск" placeholder="Поиск" className="w-48" />
              <Select items={PRIORITIES} value={priority} onValueChange={(v: string | null) => setPriority(v ?? 'normal')}>
                <SelectTrigger aria-label="Приоритет" className="w-40">
                  <SelectValue />
                </SelectTrigger>
                <SelectPopup>
                  {PRIORITIES.map((p) => (
                    <SelectItem key={p.value} value={p.value}>
                      {p.label}
                    </SelectItem>
                  ))}
                </SelectPopup>
              </Select>
              <Button>Сохранить</Button>
            </div>
            <div className="flex items-center gap-3">
              <Switch id="kit-notify" checked={notify} onCheckedChange={setNotify} />
              <Label htmlFor="kit-notify" className="text-sm text-foreground">
                Уведомлять
              </Label>
            </div>
          </CardContent>
        </Card>

        <Card>
          <CardHeader>
            <CardTitle>Таблица и диалог</CardTitle>
          </CardHeader>
          <CardContent className="flex flex-col gap-3">
            <Table>
              <TableHeader>
                <TableRow>
                  <TableHead>Задача</TableHead>
                  <TableHead>Статус</TableHead>
                </TableRow>
              </TableHeader>
              <TableBody>
                <TableRow>
                  <TableCell>Каркас и инструменты</TableCell>
                  <TableCell>
                    <Badge variant="success">Готово</Badge>
                  </TableCell>
                </TableRow>
                <TableRow>
                  <TableCell>Стенд и CI-деплой</TableCell>
                  <TableCell>
                    <Badge variant="warning">Ожидает</Badge>
                  </TableCell>
                </TableRow>
              </TableBody>
            </Table>
            <Dialog>
              <DialogTrigger render={<Button variant="outline" className="self-start" />}>Открыть диалог</DialogTrigger>
              <DialogPopup>
                <DialogHeader>
                  <DialogTitle>Диалог</DialogTitle>
                </DialogHeader>
                <DialogBody className="text-sm text-muted-foreground">Закрывается крестиком, Esc и кликом мимо.</DialogBody>
              </DialogPopup>
            </Dialog>
          </CardContent>
        </Card>

        <Card>
          <CardHeader>
            <CardTitle>Состояния</CardTitle>
          </CardHeader>
          <CardContent className="flex flex-col gap-3">
            <Notice tone="info">Справка внутри формы</Notice>
            <Notice tone="warning">Предупреждение</Notice>
            <Notice tone="error">Ошибка сохранения</Notice>
            <LoadingState />
            <EmptyState title="Пока пусто">Здесь появятся записи</EmptyState>
            <ErrorState message="Не удалось загрузить" onRetry={() => undefined} />
          </CardContent>
        </Card>
      </div>
    </PageContainer>
  );
}
