import { IconLab, Strings } from '../ui/icons';

export function LabScreen() {
  return (
    <div className="lab" data-testid="lab-screen">
      <div className="lab-inner">
        <IconLab />
        <h1 className="screen-title">Lab arrives in v2</h1>
        <Strings />
        <p>Fine-tuning and model editing will live here; nothing on this screen runs yet.</p>
      </div>
    </div>
  );
}
