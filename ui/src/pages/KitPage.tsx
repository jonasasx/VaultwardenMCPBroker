import { useState } from 'react';
import { useT } from '@/i18n/runtime';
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

/**
 * UI kit showcase: all primitives in both themes on one screen. A new primitive or a change of the contract
 * is reviewed here; the E2E tests check on it that the field, the select and the button share one height and font.
 */
export default function KitPage() {
  const t = useT();
  const PRIORITIES = [
    { value: 'high', label: t('kit.priority.high') },
    { value: 'normal', label: t('kit.priority.normal') },
    { value: 'low', label: t('kit.priority.low') },
  ];
  const [priority, setPriority] = useState('normal');
  const [notify, setNotify] = useState(true);

  return (
    <PageContainer title={t('kit.title')}>
      <div className="grid gap-4 lg:grid-cols-2">
        <Card>
          <CardHeader>
            <CardTitle>{t('kit.buttons.title')}</CardTitle>
            <CardDescription>{t('kit.buttons.description')}</CardDescription>
          </CardHeader>
          <CardContent className="flex flex-col gap-3">
            <div className="flex flex-wrap gap-2">
              <Button>{t('kit.buttons.primary')}</Button>
              <Button variant="secondary">{t('kit.buttons.secondary')}</Button>
              <Button variant="outline">{t('kit.buttons.outline')}</Button>
              <Button variant="ghost">{t('kit.buttons.ghost')}</Button>
              <Button variant="destructive">{t('kit.buttons.destructive')}</Button>
              <Button disabled>{t('kit.buttons.disabled')}</Button>
            </div>
            <div className="flex flex-wrap gap-2">
              <Badge>{t('kit.badges.default')}</Badge>
              <Badge variant="secondary">{t('kit.badges.secondary')}</Badge>
              <Badge variant="success">{t('kit.badges.success')}</Badge>
              <Badge variant="warning">{t('kit.badges.warning')}</Badge>
              <Badge variant="destructive">{t('kit.badges.destructive')}</Badge>
              <Badge variant="info">{t('kit.badges.info')}</Badge>
              <Badge variant="outline">{t('kit.badges.outline')}</Badge>
            </div>
          </CardContent>
        </Card>

        <Card>
          <CardHeader>
            <CardTitle>{t('kit.form.title')}</CardTitle>
            <CardDescription>{t('kit.form.description')}</CardDescription>
          </CardHeader>
          <CardContent className="flex flex-col gap-3">
            <div className="flex flex-col gap-1.5">
              <Label htmlFor="kit-title">{t('kit.form.nameLabel')}</Label>
              <Input id="kit-title" placeholder={t('kit.form.namePlaceholder')} />
            </div>
            <div className="flex flex-col gap-1.5">
              <Label htmlFor="kit-notes">{t('kit.form.notesLabel')}</Label>
              <Textarea id="kit-notes" placeholder={t('kit.form.notesPlaceholder')} />
            </div>
            <div data-testid="kit-controls" className="flex flex-wrap items-end gap-2">
              <Input aria-label={t('kit.form.search')} placeholder={t('kit.form.search')} className="w-48" />
              <Select items={PRIORITIES} value={priority} onValueChange={(v: string | null) => setPriority(v ?? 'normal')}>
                <SelectTrigger aria-label={t('kit.form.priority')} className="w-40">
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
              <Button>{t('kit.form.save')}</Button>
            </div>
            <div className="flex items-center gap-3">
              <Switch id="kit-notify" checked={notify} onCheckedChange={setNotify} />
              <Label htmlFor="kit-notify" className="text-sm text-foreground">
                {t('kit.form.notify')}
              </Label>
            </div>
          </CardContent>
        </Card>

        <Card>
          <CardHeader>
            <CardTitle>{t('kit.table.title')}</CardTitle>
          </CardHeader>
          <CardContent className="flex flex-col gap-3">
            <Table>
              <TableHeader>
                <TableRow>
                  <TableHead>{t('kit.table.task')}</TableHead>
                  <TableHead>{t('kit.table.status')}</TableHead>
                </TableRow>
              </TableHeader>
              <TableBody>
                <TableRow>
                  <TableCell>{t('kit.table.rowOne')}</TableCell>
                  <TableCell>
                    <Badge variant="success">{t('kit.badges.success')}</Badge>
                  </TableCell>
                </TableRow>
                <TableRow>
                  <TableCell>{t('kit.table.rowTwo')}</TableCell>
                  <TableCell>
                    <Badge variant="warning">{t('kit.badges.warning')}</Badge>
                  </TableCell>
                </TableRow>
              </TableBody>
            </Table>
            <Dialog>
              <DialogTrigger render={<Button variant="outline" className="self-start" />}>{t('kit.dialog.open')}</DialogTrigger>
              <DialogPopup>
                <DialogHeader>
                  <DialogTitle>{t('kit.dialog.title')}</DialogTitle>
                </DialogHeader>
                <DialogBody className="text-sm text-muted-foreground">{t('kit.dialog.body')}</DialogBody>
              </DialogPopup>
            </Dialog>
          </CardContent>
        </Card>

        <Card>
          <CardHeader>
            <CardTitle>{t('kit.states.title')}</CardTitle>
          </CardHeader>
          <CardContent className="flex flex-col gap-3">
            <Notice tone="info">{t('kit.states.info')}</Notice>
            <Notice tone="warning">{t('kit.states.warning')}</Notice>
            <Notice tone="error">{t('kit.states.error')}</Notice>
            <LoadingState />
            <EmptyState title={t('kit.states.emptyTitle')}>{t('kit.states.emptyBody')}</EmptyState>
            <ErrorState message={t('kit.states.loadFailed')} onRetry={() => undefined} />
          </CardContent>
        </Card>
      </div>
    </PageContainer>
  );
}
