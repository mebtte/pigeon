import Dialog from '@mui/material/Dialog';
import DialogContent from '@mui/material/DialogContent';
import DialogTitle from '@mui/material/DialogTitle';
import IconButton from '@mui/material/IconButton';
import { QRCodeSVG } from 'qrcode.react';
import { useId, useState } from 'react';
import { useBrowserLocale } from '../browserLocale.tsx';
import { shareQrValue } from '../routes.ts';
import { Icon } from './Icon.tsx';
import './share-qr.css';

type Props = { link: string; requiresPassword: boolean };

export function ShareQrCode({ link, requiresPassword, size = 184 }: Props & { size?: number }) {
  const { t } = useBrowserLocale();
  const value = shareQrValue(link);
  if (!value) return <p role="status">{t('qrLinkTooLong')}</p>;

  return (
    <figure className="share-qr">
      <QRCodeSVG value={value} size={size} level="M" marginSize={4} fgColor="var(--ink)"
        aria-label={t('shareQrCode')} />
      {requiresPassword && (
        <figcaption><Icon name="lock" size={14} />{t('passwordProtected')}</figcaption>
      )}
    </figure>
  );
}

export function ShareQrButton({ link, requiresPassword, filename }: Props & { filename: string }) {
  const { t } = useBrowserLocale();
  const [open, setOpen] = useState(false);
  const filenameId = useId();

  function close() {
    setOpen(false);
  }

  return (
    <>
      <IconButton type="button" color="primary" aria-haspopup="dialog"
        aria-label={t('showShareQrCode', { filename })} title={t('shareQrCode')}
        onClick={(event) => {
          event.currentTarget.focus();
          setOpen(true);
        }}>
        <Icon name="qr" size={19} />
      </IconButton>
      <Dialog className="share-qr-dialog" open={open} onClose={close} aria-describedby={filenameId}>
        <DialogTitle>{t('shareQrCode')}</DialogTitle>
        <IconButton className="share-qr-close" type="button" autoFocus aria-label={t('close')} onClick={close}>
          <Icon name="close" />
        </IconButton>
        <DialogContent>
          <p id={filenameId} className="share-qr-filename">{filename}</p>
          <ShareQrCode link={link} requiresPassword={requiresPassword} size={240} />
        </DialogContent>
      </Dialog>
    </>
  );
}
