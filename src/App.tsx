import { useState } from 'react';
import { BootSequence } from './components/BootSequence';
import { DesktopShell } from './components/DesktopShell';

export default function App() {
  const [booted, setBooted] = useState(false);
  const [bootTimeMs, setBootTimeMs] = useState(565);

  if (!booted) {
    return (
      <BootSequence
        onComplete={(ms) => {
          setBootTimeMs(ms);
          setBooted(true);
        }}
      />
    );
  }

  return (
    <DesktopShell
      bootTimeMs={bootTimeMs}
      onReboot={() => setBooted(false)}
    />
  );
}
