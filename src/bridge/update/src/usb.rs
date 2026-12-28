//! The PICOBOOT interface through usbfs.

use std::io;
use std::time::Duration;

use melosik_bridge_update::device::Bootloader;
use melosik_bridge_update::picoboot::Pipe;
use nusb::transfer::{Bulk, ControlIn, ControlOut, ControlType, Direction, In, Out, Recipient};
use nusb::{Endpoint, Interface, MaybeFuture};

const VENDOR: u8 = 0xff;
const INTERFACE_RESET: u8 = 0x41;
const GET_COMMAND_STATUS: u8 = 0x42;
const CONTROL: Duration = Duration::from_secs(1);
/// A new device node gets its access rights a moment after the device appears.
const OPEN_TRIES: u32 = 10;

pub struct Picoboot {
    interface: Interface,
    out: Endpoint<Bulk, Out>,
    input: Endpoint<Bulk, In>,
}

impl Picoboot {
    pub fn open(bootloader: &Bootloader) -> io::Result<Self> {
        let mut tries = 0;
        loop {
            match Self::try_open(bootloader) {
                Err(_) if tries < OPEN_TRIES => tries += 1,
                result => return result,
            }
            std::thread::sleep(Duration::from_millis(100));
        }
    }

    fn try_open(bootloader: &Bootloader) -> io::Result<Self> {
        let not_found = || io::Error::from(io::ErrorKind::NotFound);
        let device = nusb::list_devices()
            .wait()?
            .find(|d| d.busnum() == bootloader.bus && d.device_address() == bootloader.address)
            .ok_or_else(not_found)?
            .open()
            .wait()?;
        let config = device.active_configuration().map_err(io::Error::other)?;
        let vendor = config
            .interface_alt_settings()
            .find(|i| i.class() == VENDOR)
            .ok_or_else(not_found)?;
        let endpoint = |direction| {
            vendor
                .endpoints()
                .find(|e| e.direction() == direction)
                .map(|e| e.address())
                .ok_or_else(not_found)
        };
        let (out, input) = (endpoint(Direction::Out)?, endpoint(Direction::In)?);
        let interface = device.claim_interface(vendor.interface_number()).wait()?;
        Ok(Self {
            out: interface.endpoint(out)?,
            input: interface.endpoint(input)?,
            interface,
        })
    }
}

impl Pipe for Picoboot {
    fn write(&mut self, data: &[u8], timeout: Duration) -> io::Result<()> {
        self.out
            .transfer_blocking(data.to_vec().into(), timeout)
            .into_result()?;
        Ok(())
    }

    fn read(&mut self, len: usize, timeout: Duration) -> io::Result<Vec<u8>> {
        // The kernel wants whole packets, and a shorter answer ends the transfer.
        let size = len.next_multiple_of(self.input.max_packet_size());
        let data = self
            .input
            .transfer_blocking(nusb::transfer::Buffer::new(size), timeout)
            .into_result()?;
        Ok(data.into_vec())
    }

    fn reset(&mut self) -> io::Result<()> {
        self.out.clear_halt().wait()?;
        self.input.clear_halt().wait()?;
        let request = ControlOut {
            control_type: ControlType::Vendor,
            recipient: Recipient::Interface,
            request: INTERFACE_RESET,
            value: 0,
            index: self.interface.interface_number().into(),
            data: &[],
        };
        self.interface.control_out(request, CONTROL).wait()?;
        Ok(())
    }

    fn status(&mut self) -> io::Result<u32> {
        let request = ControlIn {
            control_type: ControlType::Vendor,
            recipient: Recipient::Interface,
            request: GET_COMMAND_STATUS,
            value: 0,
            index: self.interface.interface_number().into(),
            length: 16,
        };
        let answer = self.interface.control_in(request, CONTROL).wait()?;
        match answer.get(4..8) {
            Some(code) => Ok(u32::from_le_bytes([code[0], code[1], code[2], code[3]])),
            None => Err(io::ErrorKind::UnexpectedEof.into()),
        }
    }
}
