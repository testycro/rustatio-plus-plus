// Network status (public IP, VPN detection) for the desktop and WASM builds

// Helper to format bytes for log messages
export function formatBytes(bytes) {
  if (bytes === 0) return '0 B';
  const k = 1024;
  const sizes = ['B', 'KB', 'MB', 'GB', 'TB'];
  const i = Math.floor(Math.log(bytes) / Math.log(k));
  return parseFloat((bytes / Math.pow(k, i)).toFixed(2)) + ' ' + sizes[i];
}

// Known VPN provider patterns for detection
const VPN_PROVIDERS = [
  ['proton', 'ProtonVPN'],
  ['mullvad', 'Mullvad'],
  ['nordvpn', 'NordVPN'],
  ['nord', 'NordVPN'],
  ['expressvpn', 'ExpressVPN'],
  ['express', 'ExpressVPN'],
  ['surfshark', 'Surfshark'],
  ['private internet access', 'Private Internet Access'],
  ['pia', 'Private Internet Access'],
  ['windscribe', 'Windscribe'],
  ['cyberghost', 'CyberGhost'],
  ['ipvanish', 'IPVanish'],
  ['tunnelbear', 'TunnelBear'],
  ['hotspot shield', 'Hotspot Shield'],
  ['vyprvpn', 'VyprVPN'],
  ['hide.me', 'Hide.me'],
  ['perfect privacy', 'Perfect Privacy'],
  ['airvpn', 'AirVPN'],
  ['privatevpn', 'PrivateVPN'],
  ['torguard', 'TorGuard'],
  ['ivpn', 'IVPN'],
  ['ovpn', 'OVPN'],
  ['m247', 'M247 (VPN Infrastructure)'],
  ['datacamp', 'Datacamp (VPN/Proxy)'],
  ['hostwinds', 'Hostwinds (VPN/VPS)'],
  ['choopa', 'Choopa/Vultr (VPN/VPS)'],
  ['linode', 'Linode (VPN/VPS)'],
  ['digitalocean', 'DigitalOcean (VPN/VPS)'],
];

// Detect VPN provider from organization string
export function detectVpnProvider(org) {
  if (!org) return null;
  const orgLower = org.toLowerCase();
  for (const [pattern, provider] of VPN_PROVIDERS) {
    if (orgLower.includes(pattern)) {
      return provider;
    }
  }
  return null;
}

/**
 * Network status from the public address the desktop app looked up itself (through its
 * proxy, like the trackers).
 * @param {{ip: string, country?: string|null, city?: string|null, org?: string|null}} info
 */
export function publicStatusFromInfo(info) {
  const vpnProvider = detectVpnProvider(info.org);
  return {
    ip: info.ip,
    country: info.country ?? null,
    city: info.city ?? null,
    org: info.org ?? null,
    is_vpn: !!vpnProvider,
    vpn_provider: vpnProvider,
    detection_method: 'heuristic',
  };
}

// Fetch network status with fallback providers
export async function fetchNetworkStatusWithFallbacks() {
  // Try ip-api.com first (more reliable, HTTP only but CORS-friendly)
  try {
    const response = await fetch('http://ip-api.com/json', {
      method: 'GET',
    });
    if (response.ok) {
      const data = await response.json();
      if (data.query) {
        const org = data.isp || data.org;
        const vpnProvider = detectVpnProvider(org);
        return {
          ip: data.query,
          country: data.countryCode || data.country,
          city: data.city,
          org: org,
          is_vpn: !!vpnProvider,
          vpn_provider: vpnProvider,
          detection_method: 'heuristic',
        };
      }
    }
  } catch (e) {
    console.warn('ip-api.com failed, trying fallback:', e.message);
  }

  // Fallback to ipinfo.io
  try {
    const response = await fetch('https://ipinfo.io/json', {
      method: 'GET',
      headers: { Accept: 'application/json' },
    });
    if (response.ok) {
      const data = await response.json();
      const vpnProvider = detectVpnProvider(data.org);
      return {
        ip: data.ip,
        country: data.country,
        city: data.city,
        org: data.org,
        is_vpn: !!vpnProvider,
        vpn_provider: vpnProvider,
        detection_method: 'heuristic',
      };
    }
  } catch (e) {
    console.warn('ipinfo.io failed, trying fallback:', e.message);
  }

  // Last resort: ipify (just IP, no other info)
  try {
    const response = await fetch('https://api.ipify.org?format=json', {
      method: 'GET',
    });
    if (response.ok) {
      const data = await response.json();
      return {
        ip: data.ip,
        country: null,
        city: null,
        org: null,
        is_vpn: false,
        vpn_provider: null,
        detection_method: 'heuristic',
      };
    }
  } catch (e) {
    console.warn('ipify.org failed:', e.message);
  }

  throw new Error('All IP lookup services failed');
}
