/** How the devices learn to ask this computer, and what can go wrong. */
export function DnsSteps({ address }: { address: string | null }) {
  const server = address ? <strong className="select-text">{address}</strong> : "the address of this computer";
  return (
    <div className="max-w-3xl space-y-2">
      <ol className="list-decimal space-y-1 pl-5">
        <li>Start NetScope as DNS server first, so that devices get an answer.</li>
        <li>
          In the router, open the <strong>DHCP or LAN</strong> settings, not the Internet settings. Write down the DNS server that is there
          now, and enter {server} instead. For a single device, do this in its WiFi settings.
        </li>
        <li>Turn the WiFi of the devices off and on again.</li>
        <li>When you are done, put the old DNS server back.</li>
      </ol>
      <p>
        <strong>While this is set, devices have no Internet when NetScope is closed or this computer is off.</strong> Devices with encrypted
        DNS, such as Private DNS on Android, are not visible.
      </p>
    </div>
  );
}
